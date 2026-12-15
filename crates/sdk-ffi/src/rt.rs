//! The tokio runtime every call runs on. Kotlin and Swift poll a call's future
//! from their own executors, which have no reactor for the SDK's timers and
//! sockets.

use std::{future::Future, sync::OnceLock};

use tokio::runtime::Runtime;

pub(crate) fn runtime() -> &'static Runtime {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_name("anyswap")
            .build()
            // Fails only when the OS refuses the runtime its threads or its
            // reactor, which leaves nothing to run a call on.
            .expect("start the tokio runtime")
    })
}

/// Runs `future` on the runtime to its end, even when the caller stops
/// waiting, so a call that already reached the server finishes its writes.
pub(crate) async fn run<T: Send + 'static>(future: impl Future<Output = T> + Send + 'static) -> T {
    match runtime().spawn(future).await {
        Ok(output) => output,
        // The runtime lives as long as the process, so a task ends early only
        // by panicking, which goes on to the caller.
        Err(e) => std::panic::resume_unwind(e.into_panic()),
    }
}
