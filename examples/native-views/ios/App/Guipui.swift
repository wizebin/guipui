import UIKit

/// The guipui this is from. `cargo guipui update` renews it.
private let version = "0.15.0"

/// Rust's way to Swift, and back. Add your own calls in Calls.swift, and leave this as it is.
@MainActor
enum Guipui {
    typealias Doing = @MainActor (Call) -> Void

    fileprivate static var doing: [String: Doing] = [:]

    /// Does what `Handle::call` asks for with this name, on the main thread.
    static func on(_ name: String, _ does: @escaping Doing) {
        doing[name] = does
    }

    /// Makes the view of each `native(name, ..)` element there is in Rust, which then moves and goes with it. Say what there
    /// is before the application starts, as `addCalls` does.
    static func view(_ name: String, _ makes: @escaping Natives.Making) {
        Natives.making[name] = makes
    }

    /// Says something to whatever in Rust hears this name, with `Handle::on_told`.
    nonisolated static func tell(_ name: String, _ data: Data = Data()) {
        data.withUnsafeBytes { bytes in
            guipui_tell(name, bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count)
        }
    }

    nonisolated static func tell(_ name: String, _ text: String) {
        tell(name, Data(text.utf8))
    }

    /// What a screen of the system's or your own is presented from.
    static var screen: UIViewController? {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        let windows = scenes.flatMap(\.windows)
        var top = (windows.first(where: \.isKeyWindow) ?? windows.first)?.rootViewController
        while let over = top?.presentedViewController, !over.isBeingDismissed {
            top = over
        }
        return top
    }

    /// Starts the application, and never comes back.
    static func run() {
        guipui_made_for(version)
        guipui_hear_calls { id, name, nameLength, data, length in
            let name = String(decoding: UnsafeBufferPointer(start: name, count: nameLength), as: UTF8.self)
            let call = Call(id: id, name: name, data: Data(UnsafeBufferPointer(start: data, count: length)))
            MainActor.assumeIsolated {
                if name.first == Natives.apart {
                    Natives.pass(call)
                } else if let does = Guipui.doing[name] {
                    does(call)
                } else {
                    call.settle(2, Data())
                }
            }
        }
        if !Natives.making.isEmpty {
            guipui_hear_views({ what, view, name, nameLength, data, length in
                let name = String(decoding: UnsafeBufferPointer(start: name, count: nameLength), as: UTF8.self)
                let data = Data(UnsafeBufferPointer(start: data, count: length))
                MainActor.assumeIsolated { Natives.told(what, view, name, data) }
            }, { places, count in
                let places = Array(UnsafeBufferPointer(start: places, count: count))
                MainActor.assumeIsolated { Natives.place(places) }
            })
        }
        guipui_main()
    }
}

/// Something Rust has asked for. Answer it once, from any thread and whenever it's done.
final class Call: @unchecked Sendable {
    let name: String
    let data: Data
    fileprivate let id: UInt64
    private let lock = NSLock()
    private var settled = false

    fileprivate init(id: UInt64, name: String, data: Data) {
        self.id = id
        self.name = name
        self.data = data
    }

    var text: String { String(decoding: data, as: UTF8.self) }

    func answer(_ data: Data = Data()) {
        settle(0, data)
    }

    func answer(_ text: String) {
        settle(0, Data(text.utf8))
    }

    func fail(_ why: String) {
        settle(1, Data(why.utf8))
    }

    fileprivate func settle(_ state: UInt8, _ data: Data) {
        lock.lock()
        defer { lock.unlock() }
        if settled { return }
        settled = true
        data.withUnsafeBytes { bytes in
            guipui_answer(id, state, bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count)
        }
    }

    // Rust would wait for ever for one that's forgotten, as when a sheet is swiped away.
    deinit {
        fail("\(name) ended without an answer")
    }
}

/// One view of a `native` element, for whatever makes it to say what it does.
@MainActor
final class NativeView {
    let name: String
    /// What the element is given to begin with. `onData` hears of this too, and of what it's given after.
    fileprivate(set) var data: Data
    /// What in it scrolls. A drag is for that wherever it can still go that way, and otherwise for what the element is in.
    weak var scrolls: UIScrollView?
    /// Every drag that begins on it is its own, as for a map.
    var takesDrags = false
    fileprivate let id: UInt32
    fileprivate let key: String
    fileprivate var hears: ((Data) -> Void)?
    fileprivate var shown: ((Bool) -> Void)?
    fileprivate var gone: (() -> Void)?
    fileprivate var doing: [String: Guipui.Doing] = [:]
    fileprivate var kept: [AnyObject] = []
    fileprivate var view: UIView?
    fileprivate var place = Place()

    fileprivate init(id: UInt32, key: String, name: String, data: Data) {
        self.id = id
        self.key = key
        self.name = name
        self.data = data
    }

    var text: String { String(decoding: data, as: UTF8.self) }

    /// Hears what the element is given, now and each time it changes.
    func onData(_ hears: @escaping (Data) -> Void) {
        self.hears = hears
        hears(data)
    }

    /// Does what `Handle::call_view` asks of this one with this name.
    func on(_ name: String, _ does: @escaping Guipui.Doing) {
        doing[name] = does
    }

    /// True as any of it comes into sight, and false as it's scrolled out of it. For stopping a camera or a video meanwhile.
    func onShown(_ shown: @escaping (Bool) -> Void) {
        self.shown = shown
    }

    /// As its element goes, and the view with it.
    func onGone(_ gone: @escaping () -> Void) {
        self.gone = gone
    }

    /// Keeps something for as long as the view is there, such as a delegate, which most views don't.
    func keep(_ held: AnyObject) {
        kept.append(held)
    }

    /// Says something to the `on_told` of its element with this name.
    func tell(_ name: String, _ data: Data = Data()) {
        says(0, name, data)
    }

    func tell(_ name: String, _ text: String) {
        tell(name, Data(text.utf8))
    }

    fileprivate func says(_ what: UInt8, _ name: String, _ data: Data) {
        let name = Array(name.utf8)
        data.withUnsafeBytes { bytes in
            guipui_view_says(id, what, name, name.count, bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count)
        }
    }
}

private struct Place {
    var rect = CGRect.zero
    var scale: CGFloat = 1
    var size = CGSize.zero
    var seen = CGRect.zero
    var ways = 0
    var reachable = false
    var covers: [CGRect] = []

    /// A finger put down while what it's in glides is to stop that.
    var gliding: Bool { ways & 16 != 0 }

    func has(_ point: CGPoint) -> Bool {
        reachable && !gliding && seen.contains(point) && !covers.contains { $0.contains(point) }
    }
}

/// The views there are. They're behind what guipui draws, which is clear where they show.
@MainActor
enum Natives {
    typealias Making = @MainActor (NativeView) -> UIView

    fileprivate static let apart: Character = "\u{1f}"
    fileprivate static var making: [String: Making] = [:]
    fileprivate static var views: [UInt32: NativeView] = [:]
    fileprivate static var order: [UInt32] = []
    private static var key = ""
    private static let room = Room()
    private static let gate = Gate()

    fileprivate static func pass(_ call: Call) {
        let parts = call.name.split(separator: apart, maxSplits: 2, omittingEmptySubsequences: false)
        let view = views.values.first { parts.count == 3 && $0.key == parts[1] }
        guard let view, let does = view.doing[String(parts[2])] else { return call.settle(2, Data()) }
        does(call)
    }

    fileprivate static func told(_ what: UInt8, _ id: UInt32, _ name: String, _ data: Data) {
        switch what {
        case 0: key = name
        case 1: make(NativeView(id: id, key: key, name: name, data: data))
        case 2:
            views[id]?.data = data
            views[id]?.hears?(data)
        case 3:
            guard let view = views.removeValue(forKey: id) else { return }
            // What's on the screen until the next frame still has a hole where it is.
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) {
                view.view?.removeFromSuperview()
                view.gone?()
            }
        case 4: views[id]?.view?.endEditing(true)
        default: break
        }
    }

    private static func make(_ native: NativeView) {
        views[native.id] = native
        guard let makes = making[native.name] else { return NSLog("guipui: nothing makes a view called %@", native.name) }
        let view = makes(native)
        view.isHidden = true
        native.view = view
        room.addSubview(view)
    }

    /// `places` is as `guipui-window` has it in `phone/views.rs`.
    fileprivate static func place(_ places: [Float]) {
        guard let window = Guipui.drawn?.window else { return }
        if room.window != window {
            for view in [room, gate] {
                view.frame = window.bounds
                view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            }
            // UIKit puts views of its own round the one that's drawn on, so it may not be the window's.
            window.insertSubview(room, at: 0)
            window.addSubview(gate)
            room.addGestureRecognizer(Handover())
        }
        let numbers = places.map { CGFloat($0) }
        let rect = { (at: Int) in CGRect(x: numbers[at], y: numbers[at + 1], width: numbers[at + 2], height: numbers[at + 3]) }
        var at = 0
        order = []
        while at < numbers.count {
            let covers = Int(numbers[at + 14])
            var place = Place(rect: rect(at + 1), scale: numbers[at + 5], seen: rect(at + 8))
            place.size = CGSize(width: numbers[at + 6], height: numbers[at + 7])
            place.ways = Int(numbers[at + 12])
            place.reachable = numbers[at + 13] == 1
            place.covers = (0..<covers).map { rect(at + 15 + $0 * 4) }
            let id = UInt32(numbers[at])
            order.append(id)
            if let native = views[id] { put(native, place) }
            at += 15 + covers * 4
        }
    }

    private static func put(_ native: NativeView, _ place: Place) {
        let (was, now) = (!native.place.seen.isEmpty, !place.seen.isEmpty)
        native.place = place
        if was != now { native.shown?(now) }
        guard let view = native.view else { return }
        view.isHidden = !now
        view.accessibilityElementsHidden = !place.reachable
        if !now { return }
        let (size, corner) = (place.size, place.rect.origin)
        let center = CGPoint(x: corner.x + size.width * place.scale / 2, y: corner.y + size.height * place.scale / 2)
        let scale = CGAffineTransform(scaleX: place.scale, y: place.scale)
        if view.transform != scale { view.transform = scale }
        if view.bounds.size != size { view.bounds.size = size }
        if view.center != center { view.center = center }
    }

    /// The one that has a finger put down here.
    fileprivate static func at(_ point: CGPoint) -> NativeView? {
        let found = order.reversed().lazy.compactMap { views[$0] }.first { $0.place.seen.contains(point) }
        return found.flatMap { $0.place.has(point) ? $0 : nil }
    }
}

extension Guipui {
    /// What guipui draws on.
    fileprivate static var drawn: UIView? {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        return scenes.flatMap(\.windows).lazy.compactMap { $0.rootViewController?.view }.first
    }
}

/// guipui keeps clear of the screen's edges by itself. A view that knew of them would move what's in it as it's scrolled
/// under the clock.
private final class Room: UIView {
    override var safeAreaInsets: UIEdgeInsets { .zero }
}

/// Over everything, and only there to send fingers to the views behind what's drawn.
private final class Gate: UIView {
    override init(frame: CGRect) {
        super.init(frame: frame)
        isOpaque = false
        accessibilityElementsHidden = true
    }

    required init?(coder: NSCoder) { nil }

    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        guard let native = Natives.at(convert(point, to: nil)), let view = native.view else { return nil }
        guard let found = view.hitTest(convert(point, to: view), with: event) else { return nil }
        if event?.type == .touches { native.says(1, "", Data()) }
        return found
    }
}

/// Takes a drag from a view that can't scroll that way, and gives it to what it's in, if that can.
private final class Handover: UIGestureRecognizer {
    /// Less than a scroll view waits for, so as to have it first.
    private static let slop: CGFloat = 7
    private var native: NativeView?
    private var began = CGPoint.zero
    private var last = CGPoint.zero
    private var finger: UITouch?
    private var told = false

    init() {
        super.init(target: nil, action: nil)
        addTarget(self, action: #selector(tellAll))
        delaysTouchesEnded = false
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        guard finger == nil, touches.count == 1, let touch = touches.first else {
            if state == .possible { state = .failed }
            return
        }
        finger = touch
        began = touch.location(in: nil)
        native = Natives.at(began)
        last = began
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) {
        guard let finger, touches.contains(finger) else { return }
        let now = finger.location(in: nil)
        last = now
        if state != .possible { return state = .changed }
        let (across, down) = (now.x - began.x, now.y - began.y)
        if hypot(across, down) < Handover.slop { return }
        let (sideways, back) = (abs(across) > abs(down), abs(across) > abs(down) ? across > 0 : down > 0)
        guard let native, !native.takesDrags, native.place.ways & (1 << ((sideways ? 2 : 0) + (back ? 1 : 0))) != 0,
              !scrolls(native.scrolls, sideways, back)
        else { return state = .failed }
        state = .began
    }

    /// What scrolls in the view waits until this has made up its mind, or both could take the same finger.
    override func shouldBeRequiredToFail(by other: UIGestureRecognizer) -> Bool {
        other === native?.scrolls?.panGestureRecognizer
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) { end(touches, .ended) }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) { end(touches, .cancelled) }

    override func reset() {
        (native, finger) = (nil, nil)
    }

    private func end(_ touches: Set<UITouch>, _ way: State) {
        guard let finger, touches.contains(finger) else { return }
        last = finger.location(in: nil)
        state = state == .possible ? .failed : way
    }

    /// Only once UIKit has settled whose the finger is. Whatever begins here has to end here, or guipui thinks it's still held.
    @objc private func tellAll() {
        let taken = state == .cancelled || state == .failed
        if !told && !taken {
            told = true
            tell(0, began)
        }
        if !told { return }
        if !taken { tell(1, last) }
        if taken || state == .ended {
            told = false
            tell(taken ? 3 : 2, last)
        }
    }

    private func tell(_ phase: UInt8, _ point: CGPoint) {
        guipui_touch(phase, Float(point.x), Float(point.y))
    }

    private func scrolls(_ view: UIScrollView?, _ sideways: Bool, _ back: Bool) -> Bool {
        guard let view, view.isScrollEnabled else { return false }
        let (inset, offset) = (view.adjustedContentInset, view.contentOffset)
        let first = sideways ? -inset.left : -inset.top
        let last = sideways
            ? view.contentSize.width + inset.right - view.bounds.width
            : view.contentSize.height + inset.bottom - view.bounds.height
        let at = sideways ? offset.x : offset.y
        return back ? at > first + 0.5 : at < last - 0.5
    }
}
