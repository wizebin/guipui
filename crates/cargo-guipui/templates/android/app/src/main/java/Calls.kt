package {{id}}

import android.view.HapticFeedbackConstants
import com.guipui.Guipui

/** What Rust can ask of Kotlin. This one is `handle.call("buzz", "", |answer| ..)` there. */
fun MainActivity.addCalls() {
    Guipui.on("buzz") { call ->
        window.decorView.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
        call.answer()
    }
}
