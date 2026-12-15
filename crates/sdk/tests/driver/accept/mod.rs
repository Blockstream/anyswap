use anyswap_sdk::{
    driver::{self, DriverError, IntegratorTerms, Quote, TargetAmount},
    types::Chain,
};

use crate::world::{MAX_AMOUNT, MIN_AMOUNT, SERVICE_PPM, World};

/// A SwapOut quote to Bitcoin from the fake server's `/v1/info`.
fn quote(target: TargetAmount, terms: Option<IntegratorTerms>) -> Result<Quote, DriverError> {
    let info = World::bitcoin().server.info();
    driver::quote(&info, None, Some(Chain::Bitcoin), target, None, terms)
}

fn terms(service_ppm: u64, min_amount: u64, max_amount: u64) -> Option<IntegratorTerms> {
    Some(IntegratorTerms {
        service_ppm,
        min_amount,
        max_amount,
    })
}

#[test]
fn a_price_above_the_public_one_is_capped() {
    let target = TargetAmount::Receive(100_000);
    let public = quote(target, None).unwrap();

    let quote = quote(target, terms(3 * SERVICE_PPM, MIN_AMOUNT, MAX_AMOUNT)).unwrap();

    assert_eq!(quote.service_ppm, SERVICE_PPM);
    assert_eq!(quote.send_amount, public.send_amount);
}

#[test]
fn the_integrators_range_replaces_the_public_one() {
    let (min, max) = (2 * MIN_AMOUNT, 2 * MAX_AMOUNT);

    let above_public = quote(
        TargetAmount::Receive(MAX_AMOUNT + 1),
        terms(SERVICE_PPM, min, max),
    )
    .unwrap();
    let below_integrators = quote(
        TargetAmount::Receive(MIN_AMOUNT),
        terms(SERVICE_PPM, min, max),
    );

    assert_eq!(above_public.receive_amount, MAX_AMOUNT + 1);
    assert!(matches!(
        below_integrators,
        Err(DriverError::AmountOutOfRange { min: m, max: x }) if m == min && x == max
    ));
}

#[test]
fn a_send_pinned_quote_reaches_the_integrators_max() {
    let terms = terms(SERVICE_PPM, MIN_AMOUNT, 2 * MAX_AMOUNT);
    let Err(DriverError::AmountOutOfRange { max: max_send, .. }) =
        quote(TargetAmount::Send(10 * MAX_AMOUNT), terms)
    else {
        panic!("a send above the integrator's range was quoted");
    };

    let at_max = quote(TargetAmount::Send(max_send), terms).unwrap();
    let over_max = quote(TargetAmount::Send(max_send + 1), terms);

    assert_eq!(at_max.receive_amount, 2 * MAX_AMOUNT);
    assert!(matches!(
        over_max,
        Err(DriverError::AmountOutOfRange { .. })
    ));
}
