//! SwapOut: the hold invoice, the opening it buys, and our claim of it.

use anyswap_core::fee;

use super::{Action, Decision, Message, Path, Spend, hold_invoice_deadline};
use crate::{
    driver::{
        config::ChainConfig,
        observe::{Observed, Output, Spender},
        record::{CancelReason, Status, SwapRecord},
    },
    swap_script::{SpendPath, Terms},
    types::Chain,
    utxo,
};

/// A SwapOut turns on where the opening is and whether our preimage may have
/// left. Before it leaves nothing is at stake. After it leaves, every pass
/// claims the opening until a claim of it is in a block.
pub(super) fn decide(
    record: &SwapRecord,
    terms: &Terms,
    observed: &Observed,
    chain_config: &ChainConfig,
) -> Decision {
    let (opening, _strays) = observed.split(record.receive_amount);
    // Left once tried, answered with the server's key, or seen in a claim of
    // ours on chain, which a restored record learns only from the chain. A
    // keypath claim of ours shows the key came, even when the server withholds
    // it from a restored record.
    let preimage_left = record.sent.preimage
        || record.dest.server_privkey.is_some()
        || record.preimage.is_some()
        || opening.is_some_and(keypath_claim);
    let Some(opening) = opening else {
        return funding(record, observed, preimage_left);
    };
    match &opening.spend {
        Some(spend) if observed.confs(spend.height) >= chain_config.min_confs => {
            spent(opening, spend)
        }
        _ if preimage_left => claiming(record, terms, observed, chain_config, opening),
        _ => confirming(terms, observed, chain_config, opening),
    }
}

/// No confirmed opening yet. Past the funding deadline the driver asks the
/// server to cancel unless something under the script waits in the mempool,
/// and the swap ends once the server reports it canceled and nothing waits
/// there, since a reorg can put back an opening our preimage already bought.
/// Once our preimage may have left it does neither, since the server can then
/// settle the invoice and the opening is only missing from this read.
fn funding(record: &SwapRecord, observed: &Observed, preimage_left: bool) -> Decision {
    let may_end = !observed.pending && !preimage_left;
    if let Some(cancel) = record.server_cancel.as_ref().filter(|_| may_end) {
        return Decision {
            status: Status::Canceled {
                opening: None,
                reason: CancelReason::ServerCanceled(cancel.clone()),
            },
            action: None,
        };
    }
    let expires_at = hold_invoice_deadline(record.started_at, record.source.invoice.as_deref());
    let send_cancel = observed.now >= expires_at && may_end && !record.sent.cancel;
    Decision {
        status: Status::Funding {
            expires_at,
            cancel_sent: record.sent.cancel || send_cancel,
            pending: observed.pending,
        },
        action: send_cancel.then_some(Action::Send(Message::Cancel)),
    }
}

/// The preimage has not left. It goes out once the opening has `min_confs`
/// and is unspent, only while the fee estimate is within `max_fee_rate` and a
/// claim at it leaves the opening more than dust, so our claim can pay it, and
/// only while at least `claim_margin` of the CSV remains, so the claim
/// confirms before the server can refund. Past that it never does, and the
/// swap ends with the opening left to the server's refund.
fn confirming(
    terms: &Terms,
    observed: &Observed,
    chain_config: &ChainConfig,
    opening: &Output,
) -> Decision {
    let confs = observed.confs(opening.height);
    let csv_left = terms.csv.saturating_sub(confs);
    if let Some(height) = opening.height
        && csv_left < chain_config.claim_margin
    {
        return Decision {
            status: Status::Canceled {
                opening: Some(opening.utxo.txid.clone()),
                reason: CancelReason::ClaimWindowClosed {
                    at: height + terms.csv,
                },
            },
            action: None,
        };
    }
    let fee_rate = observed.fee_rate;
    let claim_pays = fee_rate <= chain_config.max_fee_rate
        && fee_rate <= utxo::max_claim_fee_rate(terms.chain, opening.value);
    let send_preimage = opening.spend.is_none()
        && confs >= chain_config.min_confs
        && csv_left >= chain_config.claim_margin
        && claim_pays;
    Decision {
        status: Status::Confirming {
            txid: opening.utxo.txid.clone(),
            confs,
            needed: chain_config.min_confs,
            max_fee_rate: chain_config.max_fee_rate,
            fee_rate_spike: (!claim_pays && !fee_rate.is_nan()).then_some(fee_rate),
        },
        action: send_preimage.then_some(Action::Send(Message::Preimage)),
    }
}

/// The preimage may have left, so the opening must become ours.
fn claiming(
    record: &SwapRecord,
    terms: &Terms,
    observed: &Observed,
    chain_config: &ChainConfig,
    opening: &Output,
) -> Decision {
    let our_claim = opening
        .spend
        .as_ref()
        .filter(|spend| spend.path != SpendPath::Csv);
    // The swap's rate while at least `claim_margin` of the CSV is left, past
    // that the estimate where it is higher, so the claim still confirms before
    // the server can refund. A record without a rate follows the estimate.
    let estimate = observed.fee_rate.min(chain_config.max_fee_rate);
    let csv_left = terms.csv.saturating_sub(observed.confs(opening.height));
    let rate = match record.claim_fee_rate {
        Some(rate) if csv_left >= chain_config.claim_margin => rate.min(chain_config.max_fee_rate),
        Some(rate) => rate.max(estimate).min(chain_config.max_fee_rate),
        None => estimate,
    };
    // Only a claim of ours in the mempool, or none yet, follows a bump: the
    // server's refund is outbid at `max_fee_rate` already, and a spend in a
    // block is final.
    let raisable = opening
        .spend
        .as_ref()
        .is_none_or(|spend| spend.path != SpendPath::Csv && spend.height.is_none());
    // A bump above `max_fee_rate` is refused, and no claim pays more than the
    // opening affords, so the offer exceeds neither.
    let offer = observed
        .fee_rate
        .min(chain_config.max_fee_rate)
        .min(utxo::max_claim_fee_rate(
            opening.utxo.chain(),
            opening.value,
        ));
    // A bump outbids the claim the mempool holds after this pass: ours, or
    // the one this pass sends at `rate` when that pays more.
    let fee_rate = our_claim.and_then(|spend| spend.fee_rate);
    let current = fee_rate.map_or(rate, |pending| pending.max(rate));
    let spike =
        raisable && offer >= replacement_rate(terms.chain, current) && !observed.fee_rate.is_nan();
    Decision {
        status: Status::Claiming {
            opening: opening.utxo.txid.clone(),
            claim: our_claim.map(|spend| spend.txid.clone()),
            confs: our_claim.map_or(0, |spend| observed.confs(spend.height)),
            fee: our_claim.and_then(|spend| spend.fee),
            fee_rate,
            fee_rate_spike: spike.then_some(offer),
        },
        action: claim(record, observed, chain_config, opening, rate),
    }
}

/// The lowest rate that replaces a claim of the same size paying `current`.
pub(crate) fn replacement_rate(chain: Chain, current: f64) -> f64 {
    current + fee::min_bump_rate(chain)
}

/// A claim of the opening at `rate`, never above what the
/// opening can pay: by keypath with the server's key, by preimage once the
/// opening has `min_confs` and the preimage was tried or seen on chain. A
/// spend still in the mempool is outbid, the server's refund at the fee
/// ceiling. A pending preimage claim or refund is outbid by preimage where it
/// may go out, since the smaller keypath claim pays less in all at the same
/// rate and can be refused. The server's key alone does not show the preimage
/// left, so a refused keypath claim keeps it with us and the payment fails
/// back. A pending keypath claim of ours without the key is a restored
/// record's, which cannot tell whether the preimage was tried, so it is
/// outbid by preimage.
fn claim(
    record: &SwapRecord,
    observed: &Observed,
    chain_config: &ChainConfig,
    opening: &Output,
    rate: f64,
) -> Option<Action> {
    let pending = opening.spend.as_ref();
    if pending.is_some_and(|spend| spend.height.is_some()) {
        // A spend in a block can no longer be replaced.
        return None;
    }
    let preimage = observed.confs(opening.height) >= chain_config.min_confs
        && (record.sent.preimage || record.preimage.is_some() || keypath_claim(opening));
    let path = match (record.dest.server_privkey, pending.map(|spend| spend.path)) {
        (Some(server_privkey), None | Some(SpendPath::Keypath)) => Path::Keypath { server_privkey },
        _ if preimage => Path::Preimage,
        (Some(server_privkey), _) => Path::Keypath { server_privkey },
        (None, _) => return None,
    };
    let affordable = utxo::max_claim_fee_rate(opening.utxo.chain(), opening.value);
    let fee_rate = match pending.map(|spend| spend.path) {
        Some(SpendPath::Csv) => chain_config.max_fee_rate,
        Some(SpendPath::Keypath | SpendPath::Preimage(_)) | None => rate,
    }
    .min(affordable);
    Some(Action::Spend(Spend::Claim {
        utxo: opening.utxo.clone(),
        path,
        fee_rate,
        replaces: pending.map(|spend| spend.txid.clone()),
    }))
}

/// Whether the opening's spend is a keypath claim, which takes our key and the
/// server's, so it is ours.
fn keypath_claim(opening: &Output) -> bool {
    opening
        .spend
        .as_ref()
        .is_some_and(|spend| spend.path == SpendPath::Keypath)
}

/// A spend of the opening reached `min_confs`. The server's key alone opens
/// only the CSV leaf, so a spend through it is the server's refund and any
/// other is our claim.
fn spent(opening: &Output, spend: &Spender) -> Decision {
    let opening = opening.utxo.txid.clone();
    let status = match spend.path {
        SpendPath::Keypath | SpendPath::Preimage(_) => Status::Completed {
            opening,
            payout: Some(spend.txid.clone()),
            fee: spend.fee,
        },
        SpendPath::Csv => Status::Canceled {
            opening: Some(opening),
            reason: CancelReason::ServerRefunded,
        },
    };
    Decision {
        status,
        action: None,
    }
}
