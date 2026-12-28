package com.guipui

import android.os.Handler
import android.os.Looper
import androidx.annotation.Keep
import java.util.concurrent.atomic.AtomicBoolean

/** Rust's way to Kotlin, and back. Add your own calls in Calls.kt, and leave this as it is. */
@Keep
object Guipui {
    private val main = Handler(Looper.getMainLooper())
    private val doing = mutableMapOf<String, (Call) -> Unit>()

    /** Does what `Handle::call` asks for with this name, on the main thread. */
    fun on(name: String, does: (Call) -> Unit) {
        doing[name] = does
    }

    /** Says something to whatever in Rust hears this name, with `Handle::hear`. */
    fun tell(name: String, data: ByteArray = ByteArray(0)) = told(name, data)

    fun tell(name: String, text: String) = told(name, text.toByteArray())

    // What Rust calls.
    @JvmStatic
    fun call(id: Long, name: String, data: ByteArray) {
        main.post {
            val call = Call(id, name, data)
            val does = doing[name]
            if (does == null) call.settle(2, ByteArray(0)) else does(call)
        }
    }

    @JvmStatic
    external fun answered(id: Long, state: Int, data: ByteArray)

    @JvmStatic
    private external fun told(name: String, data: ByteArray)
}

/** Something Rust has asked for. Answer it once, from any thread and whenever it's done. */
class Call internal constructor(private val id: Long, val name: String, val data: ByteArray) {
    private val settled = AtomicBoolean()

    val text get() = data.decodeToString()

    fun answer(data: ByteArray = ByteArray(0)) = settle(0, data)

    fun answer(text: String) = settle(0, text.toByteArray())

    fun fail(why: String) = settle(1, why.toByteArray())

    internal fun settle(state: Int, data: ByteArray) {
        if (!settled.getAndSet(true)) Guipui.answered(id, state, data)
    }
}
