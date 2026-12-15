use std::time::Duration;

use anyswap_sdk::driver::{CancelReason, ChainConfig, Config, DriverError, Refusal, Status};

use crate::world::{Behavior, Reach, World};

#[tokio::test(start_paused = true)]
async fn refuses_a_hold_invoice_that_outlasts_funding_timeout() {
    let world = World::with(
        Config::default(),
        ChainConfig {
            funding_timeout: Duration::from_secs(300),
            ..ChainConfig::bitcoin()
        },
    );

    let refused = world.try_swap_out(100_000).await;

    assert!(matches!(
        refused,
        Err(DriverError::Refused(Refusal::Invoice(_)))
    ));
}

#[tokio::test(start_paused = true)]
async fn claims_by_keypath_once_the_server_settles() {
    let world = World::bitcoin();
    let swap = world.swap_out(100_000).await;
    world.pay(&swap);
    world.server.open(swap.swap_id());
    world.chain.mine(3);
    swap.step().await.unwrap();
    let Status::Claiming {
        claim: Some(claim), ..
    } = swap.step().await.unwrap()
    else {
        panic!("the claim goes out once the server's key is in");
    };

    let status = world.finish(&swap).await;

    assert!(world.server.settled(swap.swap_id()));
    assert!(matches!(
        status,
        Status::Completed { payout: Some(payout), .. } if payout == claim
    ));
}

#[tokio::test(start_paused = true)]
async fn claims_in_the_sweep_after_the_reveal_without_waiting_to_poll() {
    let world = World::bitcoin();
    world.server.behave(Behavior {
        withhold_key: true,
        ..Behavior::default()
    });
    let swap = world.swap_out(100_000).await;
    world.pay(&swap);
    world.server.open(swap.swap_id());
    world.chain.mine(3);

    world.sweep().await;

    assert!(matches!(
        swap.status().await.unwrap(),
        Status::Claiming { claim: Some(_), .. }
    ));
}

#[tokio::test(start_paused = true)]
async fn claims_by_preimage_while_the_server_withholds_its_key() {
    let world = World::bitcoin();
    world.server.behave(Behavior {
        withhold_key: true,
        ..Behavior::default()
    });
    let swap = world.swap_out(100_000).await;
    world.pay(&swap);
    world.server.open(swap.swap_id());
    world.chain.mine(3);
    swap.step().await.unwrap();

    let status = swap.step().await.unwrap();

    assert!(world.server.settled(swap.swap_id()));
    assert!(matches!(status, Status::Claiming { claim: Some(_), .. }));
}

#[tokio::test(start_paused = true)]
async fn claims_by_preimage_while_the_server_is_down() {
    let world = World::bitcoin();
    let swap = world.swap_out(100_000).await;
    world.pay(&swap);
    world.server.open(swap.swap_id());
    world.chain.mine(3);
    world.server.behave(Behavior {
        reach: Reach::Down,
        ..Behavior::default()
    });
    swap.step().await.unwrap();

    let status = swap.step().await.unwrap();

    assert!(matches!(status, Status::Claiming { claim: Some(_), .. }));
}

#[tokio::test(start_paused = true)]
async fn claims_by_preimage_past_a_hanging_server() {
    let world = World::bitcoin();
    let swap = world.swap_out(100_000).await;
    world.pay(&swap);
    world.server.open(swap.swap_id());
    world.chain.mine(3);
    world.server.behave(Behavior {
        reach: Reach::Hang,
        ..Behavior::default()
    });
    swap.step().await.unwrap();

    let status = swap.step().await.unwrap();

    assert!(matches!(status, Status::Claiming { claim: Some(_), .. }));
}

#[tokio::test(start_paused = true)]
async fn ends_refunded_while_a_fee_spike_holds_the_preimage() {
    let world = World::bitcoin();
    let swap = world.swap_out(100_000).await;
    world.pay(&swap);
    let opening = world.server.open(swap.swap_id()).unwrap();
    world.chain.set_fee_rate(150.0);
    world.chain.mine(3);
    swap.step().await.unwrap();
    world.chain.mine(world.server.dest_csv() - 3);
    world.server.refund(swap.swap_id()).unwrap();
    world.chain.mine(3);

    let status = swap.step().await.unwrap();

    assert!(!world.server.settled(swap.swap_id()));
    assert_eq!(
        status,
        Status::Canceled {
            opening: Some(opening),
            reason: CancelReason::ServerRefunded,
        }
    );
}

#[tokio::test(start_paused = true)]
async fn holds_the_preimage_while_its_claim_cannot_pay_the_estimate() {
    let world = World::bitcoin();
    let swap = world.swap_out(10_000).await;
    world.pay(&swap);
    world.server.open(swap.swap_id());
    world.chain.set_fee_rate(80.0);
    world.chain.mine(3);

    let status = swap.step().await.unwrap();

    assert!(!world.server.settled(swap.swap_id()));
    assert!(matches!(
        status,
        Status::Confirming {
            fee_rate_spike: Some(80.0),
            ..
        }
    ));
}

#[tokio::test(start_paused = true)]
async fn claims_on_regtest_while_the_chain_has_no_fee_estimate() {
    let world = World::bitcoin();
    let swap = world.swap_out(100_000).await;
    world.pay(&swap);
    world.server.open(swap.swap_id());
    world.chain.estimates(false);

    let status = world.finish(&swap).await;

    assert!(world.server.settled(swap.swap_id()));
    assert!(matches!(status, Status::Completed { .. }));
}

#[tokio::test(start_paused = true)]
async fn claims_within_what_a_small_opening_can_pay() {
    let world = World::bitcoin();
    let swap = world.swap_out(5_000).await;
    world.pay(&swap);
    world.server.open(swap.swap_id());
    world.chain.mine(3);
    swap.step().await.unwrap();
    world.chain.set_fee_rate(48.0);

    let status = world.finish(&swap).await;

    assert!(world.server.settled(swap.swap_id()));
    assert!(matches!(status, Status::Completed { .. }));
}

#[tokio::test(start_paused = true)]
async fn restored_after_a_lost_store_claims_by_keypath() {
    let mut world = World::bitcoin();
    let swap = world.swap_out(100_000).await;
    let swap_id = swap.swap_id();
    world.pay(&swap);
    world.server.open(swap_id);
    world.chain.mine(3);
    swap.step().await.unwrap();
    world.lose_store();
    let swap = world.restore(swap_id).await;

    let status = swap.step().await.unwrap();

    assert!(matches!(status, Status::Claiming { claim: Some(_), .. }));
}

#[tokio::test(start_paused = true)]
async fn restored_gets_back_the_quoted_claim_fee_rate_without_bumps() {
    let mut world = World::bitcoin();
    let swap = world.swap_out(100_000).await;
    let swap_id = swap.swap_id();
    let quoted = swap.record().await.unwrap().claim_fee_rate;
    swap.bump(quoted.unwrap() + 10.0).await.unwrap();
    world.lose_store();

    let restored = world.restore(swap_id).await.record().await.unwrap();

    assert_eq!(restored.claim_fee_rate, quoted);
}

#[tokio::test(start_paused = true)]
async fn restored_without_the_servers_key_outbids_its_keypath_claim_once_bumped() {
    let mut world = World::bitcoin();
    let swap = world.swap_out(100_000).await;
    let swap_id = swap.swap_id();
    world.pay(&swap);
    world.server.open(swap_id);
    world.chain.mine(3);
    swap.step().await.unwrap();
    let Status::Claiming {
        claim: Some(keypath),
        ..
    } = swap.step().await.unwrap()
    else {
        panic!("the claim goes out once the server's key is in");
    };
    world.lose_store();
    world.server.behave(Behavior {
        withhold_key: true,
        hide_claim: true,
        ..Behavior::default()
    });
    world.chain.set_fee_rate(2.0 * world.chain.fee_rate());
    let swap = world.restore(swap_id).await;
    let Status::Claiming {
        fee_rate_spike: Some(spike),
        ..
    } = swap.step().await.unwrap()
    else {
        panic!("the restored claim pays the quoted rate below the estimate");
    };
    swap.bump(spike).await.unwrap();

    let status = swap.step().await.unwrap();

    assert!(matches!(
        status,
        Status::Claiming { claim: Some(claim), .. } if claim != keypath
    ));
}

#[tokio::test(start_paused = true)]
async fn claim_reorged_out_stays_claiming() {
    let world = World::bitcoin();
    let swap = world.swap_out(100_000).await;
    world.pay(&swap);
    world.server.open(swap.swap_id());
    world.chain.mine(3);
    swap.step().await.unwrap();
    let Status::Claiming {
        claim: Some(claim), ..
    } = swap.step().await.unwrap()
    else {
        panic!("the claim goes out once the server's key is in");
    };
    world.chain.mine(1);
    world.chain.reorg(1);

    let status = swap.step().await.unwrap();

    assert!(matches!(
        status,
        Status::Claiming { claim: Some(pending), confs: 0, .. } if pending == claim
    ));
}

#[tokio::test(start_paused = true)]
async fn claims_an_opening_a_reorg_puts_back_after_the_server_cancels() {
    let world = World::bitcoin();
    let swap = world.swap_out(100_000).await;
    world.pay(&swap);
    world.server.open(swap.swap_id());
    world.chain.mine(3);
    swap.step().await.unwrap();
    world.server.time_out(swap.swap_id());
    world.chain.reorg(3);

    let status = world.finish(&swap).await;

    assert!(world.server.settled(swap.swap_id()));
    assert!(matches!(status, Status::Completed { .. }));
}

#[tokio::test(start_paused = true)]
async fn holds_the_quoted_rate_through_a_spike_until_bumped_and_never_lowers_a_bump() {
    let world = World::bitcoin();
    let swap = world.swap_out(100_000).await;
    world.pay(&swap);
    world.server.open(swap.swap_id());
    world.chain.mine(3);
    swap.step().await.unwrap();
    let Status::Claiming {
        claim: Some(claim), ..
    } = swap.step().await.unwrap()
    else {
        panic!("the claim goes out once the server's key is in");
    };
    world.chain.set_fee_rate(30.0);
    let held = swap.step().await.unwrap();
    swap.bump(30.0).await.unwrap();
    let lowered = swap.bump(10.0).await;

    let bumped = swap.step().await.unwrap();

    assert!(matches!(lowered, Err(DriverError::NotBumpable(_))));
    assert_eq!(swap.record().await.unwrap().claim_fee_rate, Some(30.0));
    assert!(matches!(
        held,
        Status::Claiming { claim: Some(ref pending), fee_rate_spike: Some(spike), .. }
            if *pending == claim && spike == 30.0
    ));
    assert!(matches!(
        bumped,
        Status::Claiming { claim: Some(ref replacement), fee_rate_spike: None, .. }
            if *replacement != claim
    ));
}

#[tokio::test(start_paused = true)]
async fn quotes_the_keypath_claim_at_the_estimate() {
    let world = World::bitcoin();

    let quote = world.quote_swap_out(100_000).await.unwrap();

    assert_eq!(quote.claim_fee_rate, Some(2.0));
    assert_eq!(quote.claim_fee, Some(222));
}

#[tokio::test(start_paused = true)]
async fn quotes_the_claim_at_most_at_max_fee_rate() {
    let world = World::bitcoin();
    world.chain.set_fee_rate(150.0);

    let quote = world.quote_swap_out(100_000).await.unwrap();

    assert_eq!(quote.claim_fee_rate, Some(100.0));
    assert_eq!(quote.claim_fee, Some(11_100));
}

#[tokio::test(start_paused = true)]
async fn quotes_the_claim_at_the_relay_minimum_on_regtest_while_the_chain_is_down() {
    let world = World::bitcoin();
    world.chain.down(true);

    let quote = world.quote_swap_out(100_000).await.unwrap();

    assert_eq!(quote.claim_fee_rate, Some(1.0));
    assert_eq!(quote.claim_fee, Some(111));
}

#[tokio::test(start_paused = true)]
async fn refuses_a_claim_fee_rate_that_is_not_a_fee_rate_before_creating_the_swap() {
    let world = World::bitcoin();

    for rate in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let mut quote = world.quote_swap_out(100_000).await.unwrap();
        quote.claim_fee_rate = Some(rate);

        let refused = world.swap_out_from(quote).await;

        assert!(matches!(refused, Err(DriverError::InvalidQuote(_))));
    }
    assert_eq!(world.server.swap_count(), 0);
}

#[tokio::test(start_paused = true)]
async fn refuses_a_bump_that_is_not_a_fee_rate() {
    let world = World::bitcoin();
    let swap = world.swap_out(100_000).await;

    let refused = swap.bump(f64::NAN).await;

    assert!(matches!(refused, Err(DriverError::NotBumpable(_))));
}

#[tokio::test(start_paused = true)]
async fn refuses_a_bump_once_the_swap_has_ended() {
    let world = World::bitcoin();
    let swap = world.swap_out(100_000).await;
    let quoted = swap.record().await.unwrap().claim_fee_rate.unwrap();
    world.pay(&swap);
    world.server.open(swap.swap_id());
    let status = world.finish(&swap).await;

    let refused = swap.bump(quoted + 10.0).await;

    assert!(matches!(status, Status::Completed { .. }));
    assert!(matches!(refused, Err(DriverError::NotBumpable(_))));
}

#[tokio::test(start_paused = true)]
async fn refuses_a_bump_below_min_bump_rate_above_the_quoted_rate() {
    let world = World::bitcoin();
    let swap = world.swap_out(100_000).await;
    let quoted = swap.record().await.unwrap().claim_fee_rate.unwrap();

    let refused = swap.bump(quoted + 0.5).await;
    let accepted = swap.bump(quoted + 1.0).await;

    assert!(matches!(refused, Err(DriverError::NotBumpable(_))));
    assert!(accepted.is_ok());
}

#[tokio::test(start_paused = true)]
async fn refuses_a_bump_of_a_swap_whose_claim_follows_the_estimate() {
    let world = World::bitcoin();
    let swap = world.swap_out(100_000).await;
    let mut record = swap.record().await.unwrap();
    record.claim_fee_rate = None;
    world.save(&record).await;

    let refused = swap.bump(ChainConfig::bitcoin().max_fee_rate).await;

    assert!(matches!(refused, Err(DriverError::NotBumpable(_))));
}

#[tokio::test(start_paused = true)]
async fn refuses_a_bump_above_max_fee_rate() {
    let world = World::bitcoin();
    let swap = world.swap_out(100_000).await;

    let refused = swap.bump(ChainConfig::bitcoin().max_fee_rate + 1.0).await;

    assert!(matches!(refused, Err(DriverError::NotBumpable(_))));
}
