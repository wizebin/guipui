package com.guipui.nativeviews

import android.content.Intent
import android.os.Bundle
import android.os.Process
import androidx.core.view.WindowCompat
import com.google.androidgamesdk.GameActivity
import com.guipui.Stage

class MainActivity : GameActivity() {
    override fun onCreate(state: Bundle?) {
        addCalls()
        super.onCreate(state)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        // Used with keys, Android would tint all of it as the one thing that has the focus.
        mSurfaceView.defaultFocusHighlightEnabled = false
    }

    override fun onCreateSurfaceView() {
        super.onCreateSurfaceView()
        Stage.set(this, mSurfaceView) { processMotionEvent(it) }
    }

    // guipui reads the link from here as it's come back to.
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
    }

    // The interface runs once in a process, so another has to begin with a new one.
    override fun onDestroy() {
        Process.killProcess(Process.myPid())
        super.onDestroy()
    }
}
