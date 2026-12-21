//! The loop: `observe` reads the chain and the server into something
//! verified, `decide` is the pure choice of what to do, and each tick applies
//! it and saves what changed.

use std::cmp::Reverse;

use anyswap_core::{
    api::{CancelRequest, RevealClaimRequest, RevealPreimageRequest},
    utils::validate_user_address,
};

use super::{
    Driver, MaybeSend, MaybeSync, Registered,
    decide::{Action, Decision, Message, Path, Spend, decide, funds},
    error::{DriverError, Refusal},
    observe::{FUNDS_PER_PASS, Observed, Tips, driven, observe},
    record::{FundState, Status, SwapRecord},
    rt, wallet_error,
};
use crate::{
    swap_script::{SpendPath, SwapScript, Terms, Tx},
    types::Outpoint,
    utxo::SwapUtxo,
    wallet::SwapWallet,
};

impl<W: SwapWallet + MaybeSend + MaybeSync + 'static> Driver<W> {
    /// One pass that refunds to the swap's refund address or the hook's,
    /// taking the tip from `tips` once a pass on its chain has read it.
    pub(crate) async fn tick(
        &self,
        record: &mut SwapRecord,
        tips: &mut Tips,
    ) -> Result<(), DriverError> {
        self.pass(record, None, tips).await.map(drop)
    }

    /// One pass that refunds to `destination`, returning the refund's txid.
    pub(crate) async fn refund(
        &self,
        record: &mut SwapRecord,
        destination: &str,
    ) -> Result<Option<String>, DriverError> {
        self.pass(record, Some(destination), &mut Tips::new()).await
    }

    /// One pass: observe, keep what the server proved, decide, apply, refund
    /// what of ours is refundable, then save and announce what changed, an
    /// earlier error it clears and a server error that came or went included.
    /// A failed action or save fails the
    /// pass only at its end, so neither a message the server cannot take nor
    /// a store that cannot write holds back a refund the chain alone allows.
    /// A pass whose refund went out returns its txid instead, and the next
    /// pass retries the action.
    async fn pass(
        &self,
        record: &mut SwapRecord,
        destination: Option<&str>,
        tips: &mut Tips,
    ) -> Result<Option<String>, DriverError> {
        let terms = driven(record)?;
        let chain = self.chain(terms.chain)?;
        let script = self.core.ctx.script(&terms)?;
        let (observed, server_error) = observe(
            record,
            &terms,
            &script,
            chain,
            tips,
            &self.core.client,
            &self.config,
            self.clock.now(),
        )
        .await?;
        let before = record.clone();

        if let Some(server) = &observed.server {
            record.server_status = Some(server.label.clone());
            if record.server_cancel.is_none() {
                record.server_cancel = server.cancel.clone();
            }
        }
        if let Some(key) = observed.server_privkey() {
            record.endpoint_mut(terms.side).server_privkey = Some(key);
        }
        if let Some(preimage) = observed.preimage() {
            record.preimage = Some(preimage);
        }
        let decision = decide(record, &terms, &observed, &chain.config);
        let applied = self.apply(record, &terms, &script, decision, chain).await;
        record.funds = funds(record, &terms, &observed, &chain.config, &record.status);
        if record.status.is_terminal() && !observed.pending {
            record.ended_at.get_or_insert(observed.now);
        }
        let server_moved = {
            let mut errors = self.core.server_errors.lock().unwrap();
            match server_error.filter(|_| !record.status.is_terminal()) {
                Some(error) => errors.insert(record.swap_id, error).is_none(),
                None => errors.remove(&record.swap_id).is_some(),
            }
        };
        let saved = if *record != before {
            self.core
                .store
                .save(record)
                .await
                .map(|()| self.emit(record))
        } else {
            Ok(())
        };

        // Announced apart, so a refund that fails cannot hide what the pass
        // already saved.
        let refund = self
            .refund_funds(record, &terms, &script, &observed, chain, destination)
            .await;
        if matches!(refund, Ok(Some(_))) {
            self.core.store.save(record).await?;
            self.emit(record);
        } else {
            saved?;
            applied?;
        }
        let txid = refund?;
        let cleared = self.core.errors.lock().unwrap().remove(&record.swap_id);
        if cleared.is_some() || server_moved {
            self.emit(record);
        }
        Ok(txid)
    }

    /// Runs the decision's action and keeps its status either way, corrected
    /// by what the action did: the claim it broadcast, a cancel only once
    /// delivered.
    async fn apply(
        &self,
        record: &mut SwapRecord,
        terms: &Terms,
        script: &SwapScript,
        decision: Decision,
        chain: &Registered,
    ) -> Result<(), DriverError> {
        let Decision { action, mut status } = decision;
        let applied = match action {
            None => Ok(()),
            Some(Action::Send(message)) => {
                let sent = self.send(record, message, "deadline passed").await;
                if let Status::Funding { cancel_sent, .. } = &mut status {
                    *cancel_sent = record.sent.cancel;
                }
                sent
            }
            Some(Action::Spend(spend)) => {
                let broadcast = self.spend(record, terms, script, spend, chain).await;
                if let Ok(Some((txid, (paid, paid_rate)))) = &broadcast
                    && let Status::Claiming {
                        claim,
                        confs,
                        fee,
                        fee_rate,
                        ..
                    } = &mut status
                {
                    *claim = Some(txid.clone());
                    *confs = 0;
                    *fee = *paid;
                    *fee_rate = *paid_rate;
                }
                broadcast.map(drop)
            }
        };
        record.status = status;
        applied
    }

    async fn send(
        &self,
        record: &mut SwapRecord,
        message: Message,
        reason: &str,
    ) -> Result<(), DriverError> {
        let id = record.swap_id;
        let client = &self.core.client;
        let limit = self.config.server_timeout;
        let wallet = self.core.ctx.wallet();
        if message == Message::Preimage {
            // Tried from before the request: a crash or an error after it may
            // still have delivered the preimage, and then only a claim gets the
            // opening.
            record.sent.preimage = true;
            self.core.store.save(record).await?;
        }
        let result = match message {
            Message::Cancel => {
                let req = CancelRequest {
                    cancel_message: reason.into(),
                };
                rt::bounded(limit, client.cancel(id, &req)).await
            }
            Message::RefundKey => {
                let key = wallet.source_refund_privkey(&id).map_err(wallet_error)?;
                let req = RevealClaimRequest {
                    source_refund_privkey: hex::encode(key.secret_bytes()),
                };
                rt::bounded(limit, client.reveal_claim(id, &req)).await
            }
            Message::Preimage => {
                let preimage = wallet.preimage(&id).map_err(wallet_error)?;
                let req = RevealPreimageRequest {
                    preimage: hex::encode(preimage),
                };
                rt::bounded(limit, client.reveal_preimage(id, &req)).await
            }
        };
        match result {
            Ok(()) => {}
            Err(e) if e.transition_rejected() => {}
            Err(_) if message == Message::Preimage => {}
            Err(e) => return Err(e.into()),
        }
        *match message {
            Message::Cancel => &mut record.sent.cancel,
            Message::RefundKey => &mut record.sent.refund_key,
            Message::Preimage => &mut record.sent.preimage,
        } = true;
        if message == Message::Preimage {
            // The claim goes out in the next pass, which `run` then takes as
            // soon as this sweep ends rather than after `poll_interval`.
            self.core.wake.notify_one();
        }
        Ok(())
    }

    /// Broadcasts the claim, returning its txid, fee and fee rate, or `None`
    /// when the spend it replaces stands.
    async fn spend(
        &self,
        record: &SwapRecord,
        terms: &Terms,
        script: &SwapScript,
        spend: Spend,
        chain: &Registered,
    ) -> Result<Option<(String, (Option<u64>, Option<f64>))>, DriverError> {
        let Spend::Claim {
            utxo,
            path,
            fee_rate,
            replaces,
        } = spend;
        let id = record.swap_id;
        let wallet = self.core.ctx.wallet();
        let ours = wallet.dest_claim_privkey(&id).map_err(wallet_error)?;
        let destination = record
            .endpoint(terms.side)
            .destination
            .as_deref()
            .unwrap_or_default();
        let utxos = [utxo];
        let tx_hex = match path {
            Path::Keypath { server_privkey } => {
                script.keypath(&utxos, ours, server_privkey, destination, fee_rate)?
            }
            Path::Preimage => {
                let preimage = wallet.preimage(&id).map_err(wallet_error)?;
                script.claim_by_preimage(&utxos, ours, preimage, destination, fee_rate)?
            }
        };
        match chain.client.broadcast(&tx_hex).await {
            Ok(txid) => Ok(Some((txid, built_fee(terms, script, &tx_hex, &utxos)))),
            Err(_) if replaces.is_some() => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Refunds the `Refundable` funds in one transaction, the most valuable
    /// first and at most `FUNDS_PER_PASS`, once no refund of ours is left in
    /// the mempool, so the rest go after it is in a block: to `destination`,
    /// else the swap's refund address, else the hook's, asked only now that
    /// there is something to take and kept as the swap's once a refund to it
    /// is out. By keypath while `refund_keypath` holds the server's key, by
    /// CSV without. A refund of ours left in the mempool is rebuilt over its
    /// own funds at the current rate on every pass, on the CSV path if it took
    /// it, since the smaller keypath refund pays less in all, and a refused
    /// replacement leaves it standing.
    async fn refund_funds(
        &self,
        record: &mut SwapRecord,
        terms: &Terms,
        script: &SwapScript,
        observed: &Observed,
        chain: &Registered,
        destination: Option<&str>,
    ) -> Result<Option<String>, DriverError> {
        let pending = record.funds.iter().find_map(|fund| match &fund.state {
            FundState::Refunding { txid, .. } => Some(txid.clone()),
            _ => None,
        });
        let (utxos, replaces) = match &pending {
            Some(txid) => {
                let taken: Vec<_> = observed
                    .outputs
                    .iter()
                    .filter_map(|output| {
                        let spend = output.spend.as_ref().filter(|spend| spend.txid == *txid)?;
                        Some((output.utxo.clone(), spend.path))
                    })
                    .collect();
                let replaces = taken.first().map(|(_, path)| *path);
                (taken.into_iter().map(|(utxo, _)| utxo).collect(), replaces)
            }
            None => {
                let mut refundable: Vec<_> = observed
                    .outputs
                    .iter()
                    .filter(|output| {
                        record.funds.iter().any(|fund| {
                            fund.outpoint == output.utxo.outpoint()
                                && fund.state == FundState::Refundable
                        })
                    })
                    .collect();
                refundable.sort_by_key(|output| Reverse(output.value));
                let utxos: Vec<SwapUtxo> = refundable
                    .into_iter()
                    .take(FUNDS_PER_PASS)
                    .map(|output| output.utxo.clone())
                    .collect();
                (utxos, None)
            }
        };
        if utxos.is_empty() {
            return Ok(None);
        }
        let own = &record.endpoint(terms.side).destination;
        let (destination, asked) = match (destination, own, &self.destinations) {
            (Some(given), _, _) => (given.to_owned(), false),
            (None, Some(own), _) => (own.clone(), false),
            (None, None, Some(destinations)) => {
                let address = destinations
                    .refund_address(terms.chain)
                    .await
                    .map_err(DriverError::Destination)?;
                (address, true)
            }
            (None, None, None) => return Ok(None),
        };
        validate_user_address(
            "refund destination",
            terms.chain,
            &destination,
            self.core.ctx.network(),
        )
        .map_err(|e| Refusal::Address(e.to_string()))?;
        let fee_rate = observed.fee_rate.min(chain.config.max_fee_rate);
        let ours = self
            .core
            .ctx
            .wallet()
            .source_refund_privkey(&record.swap_id)
            .map_err(wallet_error)?;
        let keypath = match replaces {
            Some(SpendPath::Csv) => None,
            _ => record.refund_keypath(),
        };
        let tx_hex = match keypath {
            Some(server) => script.keypath(&utxos, server, ours, &destination, fee_rate)?,
            None => script.refund_by_csv(&utxos, ours, &destination, fee_rate)?,
        };
        let txid = match chain.client.broadcast(&tx_hex).await {
            // A rebuild identical to the refund it replaces changes nothing.
            Ok(txid) if pending.as_ref() == Some(&txid) => return Ok(None),
            Ok(txid) => txid,
            Err(_) if pending.is_some() => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        if asked {
            record.endpoint_mut(terms.side).destination = Some(destination);
        }
        let (fee, _) = built_fee(terms, script, &tx_hex, &utxos);
        for fund in &mut record.funds {
            if utxos.iter().any(|utxo| utxo.outpoint() == fund.outpoint) {
                fund.state = FundState::Refunding {
                    txid: txid.clone(),
                    fee,
                };
            }
        }
        Ok(Some(txid))
    }
}

/// The fee and fee rate of a spend of `utxos` just built, before any pass
/// observes it.
fn built_fee(
    terms: &Terms,
    script: &SwapScript,
    tx_hex: &str,
    utxos: &[SwapUtxo],
) -> (Option<u64>, Option<f64>) {
    let Ok(tx) = Tx::decode(terms.chain, tx_hex) else {
        return (None, None);
    };
    let value = |prev: &Outpoint| {
        let utxo = utxos.iter().find(|utxo| utxo.outpoint() == *prev)?;
        script.value(utxo)
    };
    (tx.fee(value), tx.fee_rate(value))
}
