// Any number of swaps in both directions and on both chains, driven together
// by one driver: the shape of the Rust SDK's `examples/swaps.rs`.
//
// Usage: ./gradlew run --args="bcrt1q... 50000 lnbcrt1... liquid:el1qq... liquid:30000"
//
// Arguments in any order. A number is a SwapOut receiving that many sats, an
// `ln...` string is a SwapIn invoice from your node, and anything else is the
// address the swaps of its chain pay out to: SwapOut claims and SwapIn refunds
// alike. A `liquid:` prefix puts an argument on Liquid instead of Bitcoin, with
// the genesis hash read from esplora and the asset id from the server. Pay the
// deposits and hold invoices by hand, watch the statuses, Ctrl-C when done.
// ANYSWAP_SERVER_URL, ANYSWAP_BITCOIN_ESPLORA_URL and, for Liquid swaps,
// ANYSWAP_LIQUID_ESPLORA_URL name the server and the Esplora APIs to run
// against.

import com.blockstream.anyswap.AnySwapClient
import com.blockstream.anyswap.BitcoinEsplora
import com.blockstream.anyswap.ChainClient
import com.blockstream.anyswap.Destinations
import com.blockstream.anyswap.Driver
import com.blockstream.anyswap.LiquidEsplora
import com.blockstream.anyswap.SwapContext
import com.blockstream.anyswap.Wallet
import com.blockstream.anyswap.WebSocketSignals
import com.blockstream.anyswap.amountMsatFromInvoice
import com.blockstream.anyswap.core.Chain
import com.blockstream.anyswap.generateMnemonic
import com.blockstream.anyswap.memoryStore
import com.blockstream.anyswap.sdk.TargetAmount
import kotlin.system.exitProcess
import kotlinx.coroutines.runBlocking

fun env(name: String): String =
    System.getenv(name)?.takeIf { it.isNotEmpty() } ?: error("$name is not set")

data class Spec(val chain: Chain, val value: String)

fun isAmount(value: String) = value.isNotEmpty() && value.all { it.isDigit() }

fun isInvoice(value: String) = value.startsWith("ln")

// The addresses given on the command line, one per chain, for both roles.
class GivenAddresses(private val addresses: Map<Chain, String>) : Destinations {
    override suspend fun claimAddress(chain: Chain) = addresses[chain] ?: ""

    override suspend fun refundAddress(chain: Chain) = addresses[chain] ?: ""
}

fun main(args: Array<String>) = runBlocking {
    val addresses = mutableMapOf<Chain, String>()
    val swaps = mutableListOf<Spec>()
    for (arg in args) {
        val (chain, value) = if (arg.startsWith("liquid:")) {
            Chain.LIQUID to arg.removePrefix("liquid:")
        } else {
            Chain.BITCOIN to arg
        }
        if (isAmount(value) || isInvoice(value)) swaps += Spec(chain, value) else addresses[chain] = value
    }
    if (swaps.isEmpty()) {
        System.err.println("usage: swaps [addresses] [liquid:]<sats or bolt11>...")
        exitProcess(1)
    }
    for ((chain) in swaps) {
        if (chain !in addresses) {
            val name = chain.name.lowercase()
            System.err.println("give a $name address for the $name swaps")
            exitProcess(1)
        }
    }

    val server = AnySwapClient(env("ANYSWAP_SERVER_URL"))
    val info = server.getInfo()
    // In production, restore from a stored mnemonic instead of generating one.
    val wallet = Wallet.fromMnemonic(generateMnemonic(24u), info.policy.network)
    val client = server.withWallet(wallet)
    val liquidEsplora = if (swaps.any { it.chain == Chain.LIQUID }) {
        LiquidEsplora(env("ANYSWAP_LIQUID_ESPLORA_URL"))
    } else {
        null
    }
    var ctx = SwapContext(wallet)
    if (liquidEsplora != null) {
        // Taking the asset from the server is a regtest convenience only: a wrong
        // asset id passes every later check, so outside regtest pin the known
        // asset id in configuration instead of asking the counterparty.
        val asset = info.policy.chain[Chain.LIQUID]?.asset?.get("native")?.assetId
            ?: error("the server offers no Liquid")
        ctx = ctx.withLiquid(liquidEsplora.getBlockHash(0u), asset)
    }

    var driver = Driver(ctx, client, memoryStore())
        .withChain(ChainClient.Bitcoin(BitcoinEsplora(env("ANYSWAP_BITCOIN_ESPLORA_URL"))))
        .withDestinations(GivenAddresses(addresses))
        .withSignals(WebSocketSignals(client))
    if (liquidEsplora != null) driver = driver.withChain(ChainClient.Liquid(liquidEsplora))

    for ((chain, value) in swaps) {
        if (isAmount(value)) {
            val quote = driver.quote(null, chain, TargetAmount.Receive(value.toULong()))
            val swap = driver.swapOut(quote)
            println("${swap.swapId()}: pay ${swap.claimInvoice()}")
        } else {
            val receiveAmount = amountMsatFromInvoice(value) / 1000u
            val quote = driver.quote(chain, null, TargetAmount.Receive(receiveAmount))
            val swap = driver.swapIn(quote, value)
            println("${swap.swapId()}: deposit ${swap.record().sendAmount} sats to ${swap.address()}")
        }
    }

    val updates = driver.subscribe()
    driver.run()
    while (true) {
        val swap = updates.next() ?: break
        val error = swap.error()
        if (error != null) {
            println("${swap.swapId()} error: ${error.message()}")
        } else {
            val record = swap.record()
            println("${swap.swapId()} ${record.status} (server: ${record.serverStatus ?: "unreachable"})")
        }
    }
}
