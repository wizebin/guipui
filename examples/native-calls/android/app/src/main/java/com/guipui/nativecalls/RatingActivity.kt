package com.guipui.nativecalls

import android.content.Intent
import android.os.Bundle
import android.view.Gravity
import android.widget.Button
import android.widget.LinearLayout
import android.widget.RatingBar
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.WindowCompat

/** An ordinary Android screen, shown over the interface and gone back from. */
class RatingActivity : AppCompatActivity() {
    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        WindowCompat.getInsetsController(window, window.decorView).isAppearanceLightStatusBars = true
        val question = TextView(this).apply {
            text = "How is it so far?"
            textSize = 22f
        }
        val send = Button(this).apply {
            text = "Send"
            isEnabled = false
        }
        val stars = RatingBar(this).apply {
            numStars = 5
            stepSize = 1f
            setOnRatingBarChangeListener { _, chosen, _ -> send.isEnabled = chosen > 0 }
        }
        send.setOnClickListener {
            setResult(RESULT_OK, Intent().putExtra(STARS, stars.rating.toInt()))
            finish()
        }
        val across = LinearLayout.LayoutParams.WRAP_CONTENT
        val page = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            for (part in listOf(question, stars, send)) addView(part, LinearLayout.LayoutParams(across, across))
        }
        setContentView(page)
    }

    companion object {
        const val STARS = "stars"
    }
}
