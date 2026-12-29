package com.guipui.nativeviews

import android.os.Bundle
import com.guipui.GuipuiActivity

class MainActivity : GuipuiActivity() {
    override fun onCreate(state: Bundle?) {
        addCalls()
        super.onCreate(state)
    }
}
