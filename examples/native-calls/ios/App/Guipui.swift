import UIKit

/// Rust's way to Swift, and back. Add your own calls in Calls.swift, and leave this as it is.
@MainActor
enum Guipui {
    typealias Doing = @MainActor (Call) -> Void

    fileprivate static var doing: [String: Doing] = [:]

    /// Does what `Handle::call` asks for with this name, on the main thread.
    static func on(_ name: String, _ does: @escaping Doing) {
        doing[name] = does
    }

    /// Says something to whatever in Rust hears this name, with `Handle::hear`.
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
        guipui_hear_calls { id, name, nameLength, data, length in
            let name = String(decoding: UnsafeBufferPointer(start: name, count: nameLength), as: UTF8.self)
            let call = Call(id: id, name: name, data: Data(UnsafeBufferPointer(start: data, count: length)))
            MainActor.assumeIsolated {
                if let does = Guipui.doing[name] {
                    does(call)
                } else {
                    call.settle(2, Data())
                }
            }
        }
        guipui_main()
    }
}

/// Something Rust has asked for. Answer it once, from any thread and whenever it's done.
final class Call: @unchecked Sendable {
    let name: String
    let data: Data
    private let id: UInt64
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
