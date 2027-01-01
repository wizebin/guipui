package com.guipui

import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.SurfaceTexture
import android.hardware.input.InputManager
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.Process
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.TextureView
import android.view.View
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.view.inputmethod.InputMethodManager
import android.widget.FrameLayout
import androidx.annotation.Keep
import androidx.core.view.WindowCompat
import com.google.androidgamesdk.GameActivity
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.roundToInt

/** Before the key of a view and before the name of what's asked of it. */
private const val APART = '\u001f'

/** The guipui this is from. `cargo guipui update` renews it. */
private const val VERSION = "0.16.0"

/** Rust's way to Kotlin, and back. Add your own calls in Calls.kt, and leave this as it is. */
@Keep
object Guipui {
    private val main = Handler(Looper.getMainLooper())
    private val doing = mutableMapOf<String, (Call) -> Unit>()
    internal val making = mutableMapOf<String, (NativeView) -> View>()
    internal var stage: Stage? = null
    private val early = mutableListOf<Pair<String, ByteArray>>()
    private var loaded = false

    /** Does what `Handle::call` asks for with this name, on the main thread. */
    fun on(name: String, does: (Call) -> Unit) {
        doing[name] = does
    }

    /**
     * Makes the view of each `native(name, ..)` element there is in Rust, which then moves and goes with it. Say what
     * there is before `super.onCreate`, as `addCalls` does.
     */
    fun view(name: String, makes: (NativeView) -> View) {
        making[name] = makes
    }

    /** Says something to whatever in Rust hears this name, with `Handle::on_told`. */
    fun tell(name: String, data: ByteArray = ByteArray(0)) {
        synchronized(early) {
            if (!loaded) {
                early.add(name to data)
                return
            }
        }
        told(name, data)
    }

    fun tell(name: String, text: String) = tell(name, text.toByteArray())

    /** Rust is there from `super.onCreate` on, and what was told before that is told now. */
    internal fun ready() = synchronized(early) {
        early.forEach { (name, data) -> told(name, data) }
        early.clear()
        loaded = true
    }

    // What Rust calls.
    @JvmStatic
    fun call(id: Long, name: String, data: ByteArray) {
        main.post {
            val call = Call(id, name, data)
            val does = if (name.startsWith(APART)) stage?.does(name) else doing[name]
            if (does == null) call.settle(2, ByteArray(0)) else does(call)
        }
    }

    @JvmStatic
    fun version() = VERSION

    @JvmStatic
    fun hasViews() = making.isNotEmpty()

    @JvmStatic
    fun viewTold(what: Int, view: Int, name: String, data: ByteArray) {
        main.post { stage?.told(what, view, name, data) }
    }

    @JvmStatic
    fun place(places: FloatArray) {
        stage?.expect(places)
    }

    @JvmStatic
    external fun viewSays(view: Int, what: Int, name: String, data: ByteArray)

    @JvmStatic
    external fun answered(id: Long, state: Int, data: ByteArray)

    /** A controller as it is now, or without a name as it goes. False if nobody listens. */
    @JvmStatic
    external fun padTold(id: Int, name: String, buttons: Int, leans: FloatArray): Boolean

    @JvmStatic
    private external fun told(name: String, data: ByteArray)
}

/** What `MainActivity` is made from. Whatever that has for the window or for Rust goes before `super.onCreate`. */
open class GuipuiActivity : GameActivity() {
    private var pads: Pads? = null

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        Guipui.ready()
        WindowCompat.setDecorFitsSystemWindows(window, false)
        // Used with keys, Android would tint all of it as the one thing that has the focus.
        mSurfaceView.defaultFocusHighlightEnabled = false
        pads = Pads(getSystemService(Context.INPUT_SERVICE) as InputManager)
    }

    @SuppressLint("RestrictedApi")
    override fun dispatchKeyEvent(event: KeyEvent) = pads?.pressed(event) == true || super.dispatchKeyEvent(event)

    override fun dispatchGenericMotionEvent(event: MotionEvent) =
        pads?.leant(event) == true || super.dispatchGenericMotionEvent(event)

    // What's let go of elsewhere is never heard of here.
    override fun onWindowFocusChanged(focused: Boolean) {
        super.onWindowFocusChanged(focused)
        if (!focused) pads?.letGo()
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

/** The controllers there are. Each is told of whole, as anything on it changes. */
internal class Pads(private val devices: InputManager) : InputManager.InputDeviceListener {
    private class Pad(val name: String) {
        var pressed = 0
        var pulled = 0
        val leans = FloatArray(6)
    }

    private val known = mutableMapOf<Int, Pad>()

    init {
        devices.registerInputDeviceListener(this, null)
        devices.inputDeviceIds.forEach(::onInputDeviceAdded)
    }

    override fun onInputDeviceAdded(id: Int) {
        val device = devices.getInputDevice(id) ?: return
        if (!device.supportsSource(InputDevice.SOURCE_GAMEPAD) && !device.supportsSource(InputDevice.SOURCE_JOYSTICK)) return
        known[id] = Pad(device.name.ifEmpty { "Controller" })
        tell(id)
    }

    override fun onInputDeviceRemoved(id: Int) {
        if (known.remove(id) != null) Guipui.padTold(id, "", 0, FloatArray(0))
    }

    override fun onInputDeviceChanged(id: Int) {
        if (id !in known) onInputDeviceAdded(id)
    }

    private fun tell(id: Int): Boolean {
        val pad = known[id] ?: return false
        return Guipui.padTold(id, pad.name, pad.pressed or pad.pulled, pad.leans)
    }

    fun letGo() = known.forEach { (id, pad) ->
        pad.pressed = 0
        pad.pulled = 0
        pad.leans.fill(0f)
        tell(id)
    }

    fun pressed(event: KeyEvent): Boolean {
        val pad = known[event.deviceId] ?: return false
        val bit = BITS[event.keyCode] ?: return false
        pad.pressed = if (event.action == KeyEvent.ACTION_DOWN) pad.pressed or (1 shl bit) else pad.pressed and (1 shl bit).inv()
        return tell(event.deviceId)
    }

    fun leant(event: MotionEvent): Boolean {
        val pad = known[event.deviceId] ?: return false
        if (!event.isFromSource(InputDevice.SOURCE_JOYSTICK) || event.action != MotionEvent.ACTION_MOVE) return false
        fun at(vararg axes: Int) = axes.maxOf { event.getAxisValue(it) }
        val across = event.getAxisValue(MotionEvent.AXIS_HAT_X)
        val down = event.getAxisValue(MotionEvent.AXIS_HAT_Y)
        val (left, right) = at(MotionEvent.AXIS_LTRIGGER, MotionEvent.AXIS_BRAKE) to at(MotionEvent.AXIS_RTRIGGER, MotionEvent.AXIS_GAS)
        pad.leans[0] = event.getAxisValue(MotionEvent.AXIS_X)
        pad.leans[1] = event.getAxisValue(MotionEvent.AXIS_Y)
        pad.leans[2] = event.getAxisValue(MotionEvent.AXIS_Z)
        pad.leans[3] = event.getAxisValue(MotionEvent.AXIS_RZ)
        pad.leans[4] = left
        pad.leans[5] = right
        val pulls = listOf(4 to (down < -0.5f), 5 to (down > 0.5f), 6 to (across < -0.5f), 7 to (across > 0.5f), 10 to (left > 0.5f), 11 to (right > 0.5f))
        pad.pulled = pulls.filter { it.second }.fold(0) { bits, (bit, _) -> bits or (1 shl bit) }
        return tell(event.deviceId)
    }

    private companion object {
        /** The bit of each button, in the order guipui-window has them. */
        val BITS = mapOf(
            KeyEvent.KEYCODE_BUTTON_A to 0,
            KeyEvent.KEYCODE_BUTTON_B to 1,
            KeyEvent.KEYCODE_BUTTON_X to 2,
            KeyEvent.KEYCODE_BUTTON_Y to 3,
            KeyEvent.KEYCODE_DPAD_UP to 4,
            KeyEvent.KEYCODE_DPAD_DOWN to 5,
            KeyEvent.KEYCODE_DPAD_LEFT to 6,
            KeyEvent.KEYCODE_DPAD_RIGHT to 7,
            KeyEvent.KEYCODE_BUTTON_L1 to 8,
            KeyEvent.KEYCODE_BUTTON_R1 to 9,
            KeyEvent.KEYCODE_BUTTON_L2 to 10,
            KeyEvent.KEYCODE_BUTTON_R2 to 11,
            KeyEvent.KEYCODE_BUTTON_THUMBL to 12,
            KeyEvent.KEYCODE_BUTTON_THUMBR to 13,
            KeyEvent.KEYCODE_BUTTON_SELECT to 14,
            KeyEvent.KEYCODE_BUTTON_START to 15,
            KeyEvent.KEYCODE_BUTTON_MODE to 16,
        )
    }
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

/** One view of a `native` element, for whatever makes it to say what it does. */
class NativeView internal constructor(
    val context: Context,
    internal val id: Int,
    internal val key: String,
    val name: String,
    data: ByteArray,
) {
    /** What the element is given to begin with. `onData` hears of this too, and of what it's given after. */
    var data = data
        internal set

    /** What in it scrolls. A drag is for that wherever it can still go that way, and otherwise for what the element is in. */
    var scrolls: View? = null

    /** Every drag that begins on it is its own, as for a map. */
    var takesDrags = false

    internal var hears: ((ByteArray) -> Unit)? = null
    internal var shown: ((Boolean) -> Unit)? = null
    internal var gone: (() -> Unit)? = null
    internal var back: (() -> Boolean)? = null
    internal val doing = mutableMapOf<String, (Call) -> Unit>()
    internal var view: View? = null
    internal var place = Place()

    val text get() = data.decodeToString()

    /** Hears what the element is given, now and each time it changes. */
    fun onData(hears: (ByteArray) -> Unit) {
        this.hears = hears
        hears(data)
    }

    /** Does what `Handle::call_view` asks of this one with this name. */
    fun on(name: String, does: (Call) -> Unit) {
        doing[name] = does
    }

    /** Goes back within the view, as through the pages it has shown. False if there's nothing to go back to. */
    fun onBack(back: () -> Boolean) {
        this.back = back
    }

    /** True as any of it comes into sight, and false as it's scrolled out of it. For stopping a camera or a video meanwhile. */
    fun onShown(shown: (Boolean) -> Unit) {
        this.shown = shown
    }

    /** As its element goes, and the view with it. */
    fun onGone(gone: () -> Unit) {
        this.gone = gone
    }

    /** Says something to the `on_told` of its element with this name. */
    fun tell(name: String, data: ByteArray = ByteArray(0)) = Guipui.viewSays(id, 0, name, data)

    fun tell(name: String, text: String) = tell(name, text.toByteArray())
}

internal class Place(
    val rect: RectF = RectF(),
    val scale: Float = 1f,
    val width: Int = 0,
    val height: Int = 0,
    val seen: RectF = RectF(),
    val ways: Int = 0,
    val reachable: Boolean = false,
    val covers: List<RectF> = emptyList(),
) {
    /** A finger put down while what it's in glides is to stop that. */
    val gliding get() = ways and 16 != 0
}

/**
 * The views there are, and over them what guipui draws, which is clear where they show. It's drawn in the same window as
 * they are, or they would come apart as they move. Without any views it isn't there, and guipui draws on GameActivity's own.
 */
@SuppressLint("ViewConstructor")
internal class Stage private constructor(
    private val activity: GameActivity,
    private val surface: SurfaceView,
    private val touched: (MotionEvent) -> Boolean,
) : FrameLayout(activity), TextureView.SurfaceTextureListener {
    private enum class Whose { NOBODY, GUIPUI, UNDECIDED, NATIVE }

    private val views = mutableMapOf<Int, NativeView>()
    private val drawn = TextureView(activity)
    private var opaque = false
    private val turn = Object()
    private var awaited = false
    private var coming: FloatArray? = null
    private var order = emptyList<Int>()
    private var key = ""
    private var held: Held? = null
    private var whose = Whose.NOBODY
    private var native: NativeView? = null
    private var focused: NativeView? = null
    private var began: MotionEvent? = null
    private val keyboard = activity.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
    private val settle = Runnable { newest()?.let(::put) }
    private val tidy = Runnable {
        if (focused != null && activity.currentFocus?.onCheckIsTextEditor() != true) hideKeyboard()
    }

    companion object {
        /** Before the application starts. `touched` gives guipui a touch. */
        fun set(activity: GameActivity, surface: SurfaceView, touched: (MotionEvent) -> Boolean) {
            if (!Guipui.hasViews()) return
            // It stays for typing and for screen readers, which go by it, and is drawn on no more.
            surface.holder.removeCallback(activity)
            val stage = Stage(activity, surface, touched)
            Guipui.stage = stage
            (surface.parent as ViewGroup).addView(stage, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        }
    }

    init {
        drawn.isOpaque = false
        drawn.importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
        drawn.surfaceTextureListener = this
        addView(drawn, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
    }

    internal fun does(called: String): ((Call) -> Unit)? {
        val parts = called.split(APART, limit = 3)
        return views.values.firstOrNull { it.key == parts.getOrNull(1) }?.doing?.get(parts.getOrNull(2))
    }

    internal fun told(what: Int, id: Int, name: String, data: ByteArray) {
        val native = views[id]
        when (what) {
            0 -> key = name
            1 -> make(NativeView(activity, id, key, name, data))
            2 -> native?.let {
                it.data = data
                it.hears?.invoke(data)
            }
            3 -> native?.let {
                views.remove(id)
                if (focused === it) focused = null
                // What's on the screen until the next frame still has a hole where it is.
                postDelayed({
                    removeView(it.view)
                    it.gone?.invoke()
                }, 50)
            }
            4 -> {
                focused = null
                if (native?.view?.hasFocus() == true) {
                    hideKeyboard()
                    surface.requestFocus()
                }
            }
            6 -> {
                opaque = true
                invalidate()
            }
            5 -> {
                val went = native?.back?.invoke() == true
                Guipui.viewSays(id, 2, "", byteArrayOf(if (went) 1 else 0))
            }
        }
    }

    private fun make(native: NativeView) {
        views[native.id] = native
        val makes = Guipui.making[native.name] ?: return
        val view = makes(native)
        view.visibility = INVISIBLE
        view.pivotX = 0f
        view.pivotY = 0f
        native.view = view
        addView(view, childCount - 1, LayoutParams(0, 0))
        newest()?.let(::put)
    }

    /**
     * On Rust's thread, before it draws the frame these go with. It waits for the frame before to be taken up, so that the
     * next to be is always this one.
     */
    internal fun expect(places: FloatArray) {
        synchronized(turn) {
            if (awaited) turn.wait(50)
            awaited = true
            coming = places
        }
    }

    private fun newest() = synchronized(turn) { coming }

    override fun onSurfaceTextureUpdated(texture: SurfaceTexture) {
        val places = synchronized(turn) {
            awaited = false
            turn.notifyAll()
            coming
        }
        places?.let(::put)
        removeCallbacks(settle)
        postDelayed(settle, 100)
    }

    /** `places` is as `guipui-window` has it in `phone/views.rs`. */
    private fun put(places: FloatArray) {
        fun rect(at: Int) = RectF(places[at], places[at + 1], places[at] + places[at + 2], places[at + 1] + places[at + 3])
        var at = 0
        val ids = mutableListOf<Int>()
        while (at < places.size) {
            val id = places[at].toInt()
            val covers = List(places[at + 14].toInt()) { rect(at + 15 + it * 4) }
            val (ways, reachable) = places[at + 12].toInt() to (places[at + 13] == 1f)
            ids.add(id)
            val (width, height) = places[at + 6].roundToInt() to places[at + 7].roundToInt()
            val place = Place(rect(at + 1), places[at + 5], width, height, rect(at + 8), ways, reachable, covers)
            views[id]?.let { put(it, place) }
            at += 15 + covers.size * 4
        }
        order = ids
        if (opaque) invalidate()
    }

    private fun put(native: NativeView, place: Place) {
        val (was, now) = !native.place.seen.isEmpty to !place.seen.isEmpty
        native.place = place
        if (was != now) native.shown?.invoke(now)
        val view = native.view ?: return
        view.visibility = if (now) VISIBLE else INVISIBLE
        if (!now) return
        view.importantForAccessibility =
            if (place.reachable) IMPORTANT_FOR_ACCESSIBILITY_AUTO else IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        if (view.layoutParams.width != place.width || view.layoutParams.height != place.height) {
            view.layoutParams = LayoutParams(place.width, place.height)
        }
        view.scaleX = place.scale
        view.scaleY = place.scale
        view.translationX = place.rect.left.roundToInt().toFloat()
        view.translationY = place.rect.top.roundToInt().toFloat()
    }

    // Leaves out what's drawn wherever a view shows, for want of it being clear there.
    override fun drawChild(canvas: Canvas, child: View, time: Long): Boolean {
        if (!opaque || child !== drawn) return super.drawChild(canvas, child, time)
        val kept = canvas.save()
        for (native in order.mapNotNull { views[it] }) {
            val shows = Path().apply { addRect(native.place.seen, Path.Direction.CW) }
            for (cover in native.place.covers) shows.op(Path().apply { addRect(cover, Path.Direction.CW) }, Path.Op.DIFFERENCE)
            canvas.clipOutPath(shows)
        }
        return super.drawChild(canvas, child, time).also { canvas.restoreToCount(kept) }
    }

    /** The one that's in front here, unless something of guipui's is over it. */
    private fun at(x: Float, y: Float): NativeView? {
        val found = order.asReversed().mapNotNull { views[it] }.firstOrNull { it.place.seen.contains(x, y) } ?: return null
        return found.takeIf { it.place.reachable && it.place.covers.none { cover -> cover.contains(x, y) } }
    }

    private fun within(view: View, event: MotionEvent, gives: (MotionEvent) -> Boolean): Boolean {
        val moved = MotionEvent.obtain(event)
        moved.transform(Matrix().also(view.matrix::invert))
        return gives(moved).also { moved.recycle() }
    }

    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        val action = event.actionMasked
        if (action == MotionEvent.ACTION_DOWN) begin(event)
        if (action == MotionEvent.ACTION_POINTER_DOWN && whose == Whose.UNDECIDED) whose = Whose.NATIVE
        if (action == MotionEvent.ACTION_MOVE && whose == Whose.UNDECIDED) decide(event)
        val view = native?.view
        if (whose == Whose.GUIPUI || view == null) touched(event) else within(view, event, view::dispatchTouchEvent)
        if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) {
            whose = Whose.NOBODY
            native = null
            // Whatever was pressed has asked for the keyboard by then, if it takes typing.
            removeCallbacks(tidy)
            if (focused != null) postDelayed(tidy, 250)
        }
        return true
    }

    private fun begin(event: MotionEvent) {
        native = at(event.x, event.y)?.takeIf { !it.place.gliding }
        whose = if (native == null) Whose.GUIPUI else Whose.UNDECIDED
        began?.recycle()
        began = MotionEvent.obtain(event)
        native?.let {
            focused = it
            Guipui.viewSays(it.id, 1, "", ByteArray(0))
        }
    }

    /** Takes a drag from a view that can't scroll that way, and gives it to what it's in, if that can. */
    private fun decide(event: MotionEvent) {
        val (native, began) = (native ?: return) to (began ?: return)
        val (across, down) = (event.x - began.x) to (event.y - began.y)
        // Less than a view waits for, so as to have it first.
        if (hypot(across, down) < ViewConfiguration.get(context).scaledTouchSlop * 0.7f) return
        val sideways = abs(across) > abs(down)
        val back = if (sideways) across > 0 else down > 0
        val way = 1 shl ((if (sideways) 2 else 0) + (if (back) 1 else 0))
        val step = if (back) -1 else 1
        val own = native.scrolls?.run { if (sideways) canScrollHorizontally(step) else canScrollVertically(step) } == true
        whose = Whose.NATIVE
        if (own || native.takesDrags || native.place.ways and way == 0) return
        whose = Whose.GUIPUI
        val cancel = MotionEvent.obtain(event).apply { action = MotionEvent.ACTION_CANCEL }
        native.view?.let { within(it, cancel, it::dispatchTouchEvent) }
        cancel.recycle()
        touched(began)
    }

    override fun dispatchHoverEvent(event: MotionEvent): Boolean {
        val view = at(event.x, event.y)?.view ?: return surface.dispatchGenericMotionEvent(event)
        return within(view, event, view::dispatchGenericMotionEvent)
    }

    private fun hideKeyboard() {
        keyboard.hideSoftInputFromWindow(windowToken, 0)
    }

    override fun onSurfaceTextureAvailable(texture: SurfaceTexture, width: Int, height: Int) {
        val held = Held(Surface(texture), width, height)
        this.held = held
        activity.surfaceCreated(held)
        activity.surfaceChanged(held, PixelFormat.RGBA_8888, width, height)
    }

    override fun onSurfaceTextureSizeChanged(texture: SurfaceTexture, width: Int, height: Int) {
        val held = held ?: return
        held.width = width
        held.height = height
        activity.surfaceChanged(held, PixelFormat.RGBA_8888, width, height)
    }

    override fun onSurfaceTextureDestroyed(texture: SurfaceTexture): Boolean {
        held?.let {
            activity.surfaceDestroyed(it)
            it.own.release()
        }
        held = null
        return true
    }
}

/** What GameActivity takes a surface from. */
private class Held(val own: Surface, var width: Int, var height: Int) : SurfaceHolder {
    override fun getSurface() = own
    override fun getSurfaceFrame() = Rect(0, 0, width, height)
    override fun isCreating() = false
    override fun addCallback(callback: SurfaceHolder.Callback?) {}
    override fun removeCallback(callback: SurfaceHolder.Callback?) {}
    @Deprecated("Deprecated in Java")
    override fun setType(type: Int) {}
    override fun setFixedSize(width: Int, height: Int) {}
    override fun setSizeFromLayout() {}
    override fun setFormat(format: Int) {}
    override fun setKeepScreenOn(on: Boolean) {}
    override fun lockCanvas(): Canvas? = null
    override fun lockCanvas(dirty: Rect?): Canvas? = null
    override fun unlockCanvasAndPost(canvas: Canvas?) {}
}
