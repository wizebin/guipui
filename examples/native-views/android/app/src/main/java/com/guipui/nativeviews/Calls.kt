package com.guipui.nativeviews

import android.Manifest.permission.CAMERA
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.SurfaceTexture
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.os.Handler
import android.os.Looper
import android.util.Size
import android.view.Gravity
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.view.ViewTreeObserver
import android.webkit.WebChromeClient
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import com.guipui.Guipui
import com.guipui.NativeView
import kotlin.math.max

/** The views Rust gives room to, with `native("web", ..)` and so on. */
fun MainActivity.addCalls() {
    Guipui.view("web", ::web)
    Guipui.view("map", ::map)
    Guipui.view("camera") { view -> CameraView(this, view) }
}

@SuppressLint("SetJavaScriptEnabled")
private fun web(view: NativeView): View {
    val page = WebView(view.context)
    page.settings.javaScriptEnabled = true
    page.webViewClient = WebViewClient()
    page.webChromeClient = object : WebChromeClient() {
        override fun onReceivedTitle(web: WebView, title: String) = view.tell("title", title)
    }
    view.scrolls = page
    view.onData { page.loadDataWithBaseURL("https://example.com/", it.decodeToString(), "text/html", "utf-8", null) }
    view.on("reload") { call ->
        page.reload()
        call.answer()
    }
    view.on("back") { call ->
        page.goBack()
        call.answer()
    }
    view.onBack { page.canGoBack().also { if (it) page.goBack() } }
    view.onGone { page.destroy() }
    return page
}

/** It's given degrees north and degrees east. Android has no map of its own without a key from Google, so this is a page. */
@SuppressLint("SetJavaScriptEnabled")
private fun map(view: NativeView): View {
    val page = WebView(view.context)
    page.settings.javaScriptEnabled = true
    page.webViewClient = WebViewClient()
    view.takesDrags = true
    view.onData {
        val (north, east) = it.decodeToString().split(" ").map(String::toDouble)
        val box = listOf(east - 0.01, north - 0.006, east + 0.01, north + 0.006).joinToString("%2C")
        page.loadUrl("https://www.openstreetmap.org/export/embed.html?bbox=$box&layer=mapnik")
    }
    view.onGone { page.destroy() }
    return page
}

/** As wide and tall as it takes for what the camera sees to fill it. */
private class CameraView(private val activity: MainActivity, view: NativeView) : FrameLayout(activity),
    SurfaceHolder.Callback, ViewTreeObserver.OnWindowFocusChangeListener {
    private val cameras = activity.getSystemService(Context.CAMERA_SERVICE) as CameraManager
    private val main = Handler(Looper.getMainLooper())
    private val seen = SurfaceView(activity)
    private var ready = false
    private var shown = false
    private var opening = false
    private var camera: CameraDevice? = null

    init {
        setBackgroundColor(Color.DKGRAY)
        seen.holder.addCallback(this)
        addView(seen, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT, Gravity.CENTER))
        if (activity.checkSelfPermission(CAMERA) != PackageManager.PERMISSION_GRANTED) {
            activity.requestPermissions(arrayOf(CAMERA), 1)
        }
        view.onShown {
            shown = it
            if (it) start() else stop()
        }
        view.onGone {
            shown = false
            stop()
        }
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        viewTreeObserver.addOnWindowFocusChangeListener(this)
    }

    override fun onDetachedFromWindow() {
        viewTreeObserver.removeOnWindowFocusChangeListener(this)
        super.onDetachedFromWindow()
    }

    // The system's question about the camera has been closed, perhaps with a yes.
    override fun onWindowFocusChanged(focused: Boolean) {
        super.onWindowFocusChanged(focused)
        if (focused) start()
    }

    private fun behind() = cameras.cameraIdList.firstOrNull {
        val faces = cameras.getCameraCharacteristics(it).get(CameraCharacteristics.LENS_FACING)
        faces == CameraCharacteristics.LENS_FACING_BACK
    } ?: cameras.cameraIdList.firstOrNull()

    private fun size(id: String): Size {
        val all = cameras.getCameraCharacteristics(id).get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)
        val sizes = all?.getOutputSizes(SurfaceTexture::class.java).orEmpty().filter { it.width <= 1920 && it.height <= 1440 }
        return sizes.maxByOrNull { it.width * it.height } ?: Size(1280, 720)
    }

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        super.onLayout(changed, left, top, right, bottom)
        val size = behind()?.let(::size) ?: return
        val (width, height) = (right - left) to (bottom - top)
        // The camera's own way up is on its side while the phone is held upright.
        val (across, down) = if (height > width) size.height to size.width else size.width to size.height
        val scale = max(width.toFloat() / across, height.toFloat() / down)
        val (wide, tall) = (across * scale).toInt() to (down * scale).toInt()
        seen.layout((width - wide) / 2, (height - tall) / 2, (width + wide) / 2, (height + tall) / 2)
    }

    private fun start() {
        val id = behind() ?: return
        if (!ready || !shown || opening || camera != null) return
        if (activity.checkSelfPermission(CAMERA) != PackageManager.PERMISSION_GRANTED) return
        opening = true
        cameras.openCamera(id, object : CameraDevice.StateCallback() {
            override fun onOpened(device: CameraDevice) {
                opening = false
                camera = device
                if (ready && shown) show(device) else stop()
            }

            override fun onDisconnected(device: CameraDevice) = lost(device)

            override fun onError(device: CameraDevice, error: Int) = lost(device)
        }, main)
    }

    private fun lost(device: CameraDevice) {
        opening = false
        camera = null
        device.close()
    }

    @Suppress("DEPRECATION")
    private fun show(device: CameraDevice) {
        val surface = seen.holder.surface
        val wanted = device.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW).apply { addTarget(surface) }.build()
        device.createCaptureSession(listOf(surface), object : CameraCaptureSession.StateCallback() {
            override fun onConfigured(session: CameraCaptureSession) {
                if (camera === device) session.setRepeatingRequest(wanted, null, main)
            }

            override fun onConfigureFailed(session: CameraCaptureSession) {}
        }, main)
    }

    private fun stop() {
        camera?.close()
        camera = null
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        behind()?.let(::size)?.let { holder.setFixedSize(it.width, it.height) }
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        ready = true
        start()
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        ready = false
        stop()
    }
}
