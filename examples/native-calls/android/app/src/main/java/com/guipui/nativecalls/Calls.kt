package com.guipui.nativecalls

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Bitmap
import android.graphics.ImageDecoder
import android.hardware.biometrics.BiometricManager.Authenticators
import android.hardware.biometrics.BiometricPrompt
import android.net.Uri
import android.os.BatteryManager
import android.os.Build
import android.os.CancellationSignal
import android.view.HapticFeedbackConstants
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia
import androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult
import com.guipui.Call
import com.guipui.Guipui
import java.io.ByteArrayOutputStream
import kotlin.concurrent.thread

private const val MOST = 1024

/** What Rust can ask of Kotlin. */
fun MainActivity.addCalls() {
    Guipui.on("share", ::share)
    Guipui.on("unlock", ::unlock)
    Guipui.on("buzz") { call ->
        window.decorView.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
        call.answer()
    }
    addPhoto()
    addRating()
    tellOfBattery()
}

private fun MainActivity.share(call: Call) {
    val given = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, call.text)
    startActivity(Intent.createChooser(given, null))
    // Android doesn't say whether it was.
    call.answer("Offered")
}

private fun MainActivity.unlock(call: Call) {
    val prompt = BiometricPrompt.Builder(this).setTitle("Show that it's you")
    if (Build.VERSION.SDK_INT >= 30) {
        prompt.setAllowedAuthenticators(Authenticators.BIOMETRIC_WEAK or Authenticators.DEVICE_CREDENTIAL)
    } else {
        prompt.setNegativeButton("Cancel", mainExecutor) { _, _ -> call.fail("it was put away") }
    }
    val heard = object : BiometricPrompt.AuthenticationCallback() {
        override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) = call.answer("Unlocked")

        override fun onAuthenticationError(code: Int, why: CharSequence) = call.fail(why.toString())
    }
    prompt.build().authenticate(CancellationSignal(), mainExecutor, heard)
}

// What's asked of another screen has to be said before the activity starts.
private fun MainActivity.addPhoto() {
    var waiting: Call? = null
    val picker = registerForActivityResult(PickVisualMedia()) { photo ->
        val call = waiting ?: return@registerForActivityResult
        waiting = null
        if (photo == null) call.fail("nothing was picked") else thread { answerWith(photo, call) }
    }
    Guipui.on("photo") { call ->
        waiting?.fail("another was asked for")
        waiting = call
        picker.launch(PickVisualMediaRequest(PickVisualMedia.ImageOnly))
    }
}

private fun MainActivity.answerWith(photo: Uri, call: Call) {
    try {
        val picture = ImageDecoder.decodeBitmap(ImageDecoder.createSource(contentResolver, photo)) { decoder, info, _ ->
            val longest = maxOf(info.size.width, info.size.height)
            if (longest > MOST) {
                decoder.setTargetSize(
                    maxOf(1, info.size.width * MOST / longest),
                    maxOf(1, info.size.height * MOST / longest),
                )
            }
            decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
        }
        val png = ByteArrayOutputStream()
        picture.compress(Bitmap.CompressFormat.PNG, 100, png)
        call.answer(png.toByteArray())
    } catch (problem: Exception) {
        call.fail(problem.message ?: "it couldn't be read")
    }
}

private fun MainActivity.addRating() {
    var waiting: Call? = null
    val screen = registerForActivityResult(StartActivityForResult()) { result ->
        val stars = result.data?.getIntExtra(RatingActivity.STARS, 0) ?: 0
        if (stars > 0) waiting?.answer("$stars") else waiting?.fail("it was put away")
        waiting = null
    }
    Guipui.on("rate") { call ->
        waiting?.fail("another was asked for")
        waiting = call
        screen.launch(Intent(this, RatingActivity::class.java))
    }
}

private fun MainActivity.tellOfBattery() {
    val heard = object : BroadcastReceiver() {
        override fun onReceive(context: Context, news: Intent) {
            val level = news.getIntExtra(BatteryManager.EXTRA_LEVEL, 0)
            val full = news.getIntExtra(BatteryManager.EXTRA_SCALE, 100)
            Guipui.tell("battery", "${level * 100 / full}")
        }
    }
    window.decorView.post { registerReceiver(heard, IntentFilter(Intent.ACTION_BATTERY_CHANGED)) }
}
