# Swift and Kotlin

What guipui has no word for, an application does in Swift and in Kotlin: sharing, a face or a fingerprint, a camera, buying something.
Rust asks for it by name, and gets a message with the answer. This is for an application that runs [on a phone](mobile.md) already.

| To | In Rust | In Swift and Kotlin |
| --- | --- | --- |
| ask for something once | `handle.call(name, given, message)` | `Guipui.on(name)` |
| be told of something as it happens | `handle.on_told(name, message)` | `Guipui.tell(name, data)` |
| show a view of the system's own | `native(name, given)` | `Guipui.view(name)`, or `mac_view(name, ..)` in Rust |
| ask one of those views for something | `handle.call_view(key, name, given, message)` | `view.on(name)` |
| be told of something by a view | `.on_told(name, message)` | `view.tell(name, data)` |

`Guipui.on` and `Guipui.view` go in `addCalls`, which is in `ios/App/Calls.swift` and in the `Calls.kt` beside `MainActivity.kt`.
`Guipui.tell` can be called from anywhere, there too: what's told before Rust is listening waits for it.

## Asking for something

Rust asks by a name of your choosing:

```rust,ignore
self.handle.call("share", self.note.clone(), Message::Shared);
```

`call` takes text or bytes, and makes a message of the answer: `Ok(Data)`, or `Err(NativeError)` with why not. In `ios/App/Calls.swift`:

```swift
Guipui.on("share") { call in
    guard let screen = Guipui.screen else { return call.fail("there's nowhere to show it") }
    let sheet = UIActivityViewController(activityItems: [call.text], applicationActivities: nil)
    sheet.completionWithItemsHandler = { _, shared, _, _ in call.answer(shared ? "yes" : "no") }
    screen.present(sheet, animated: true)
}
```

And in `Calls.kt`, beside `MainActivity.kt`:

```kotlin
Guipui.on("share") { call ->
    val given = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, call.text)
    startActivity(Intent.createChooser(given, null))
    call.answer("offered")
}
```

Both run on the main thread, and can answer later and from any other. Answer each call once: an iPhone answers for one that's
forgotten, as when its sheet is swiped away, but Android can't tell. A whole screen is shown in the same way. On an iPhone it's
presented from `Guipui.screen`, in SwiftUI with a `UIHostingController`. On Android it's an activity, whose
`registerForActivityResult` has to be in `addCalls` itself and not in a call.

## Being told

For news that nobody asked for, such as the battery's, hear of it by a name in Rust and tell it from either:

```rust,ignore
handle.on_told("battery", |level| Message::Battery(level.text().into_owned()));
```

```swift
Guipui.tell("battery", "80")
```

## What goes across

Text or bytes, copied from one side to the other. For more than one thing, agree on JSON, or on anything else both can read:

```rust,ignore
let asked = serde_json::json!({ "title": self.title, "minutes": 25 });
self.handle.call("remind", asked.to_string(), Message::Reminded);
```

```swift
struct Reminder: Decodable { let title: String; let minutes: Int }

Guipui.on("remind") { call in
    guard let asked = try? JSONDecoder().decode(Reminder.self, from: call.data) else { return call.fail("that's no reminder") }
    remind(asked.title, after: asked.minutes)
    call.answer()
}
```

```kotlin
Guipui.on("remind") { call ->
    val asked = JSONObject(call.text)
    remind(asked.getString("title"), asked.getInt("minutes"))
    call.answer()
}
```

An answer is `Err(NativeError::Failed(why))` after `call.fail(why)`, and `Err(NativeError::Missing)` where nothing goes by that name, as on a
desk. Show the first to whoever is there, and do without on the second.

They run on the thread that draws, so do what takes long on another and answer from there. A large file is better written to
the application's own folder, from `guipui_window::folder::own_folder`, by one side and read by the other, with only its path going across.

Names are the whole application's, and the last to take one has it. That's no trouble among your own. For Swift and Kotlin that several
applications are to share, begin each name with the library's, as in `camera/open`, and give it a Rust function so that nobody has
to write it.

## A library made for the phone

It goes into the phone's own project as in any other application, and is then used from `Calls.swift` or `Calls.kt`.

**iPhone.** Open `ios/App.xcodeproj` in Xcode, choose File and then Add Package Dependencies, give the package's address, and add it to the
App target. One on your Mac is added in the same place, with Add Local. Then `import` it. For a library that comes as an `.xcframework`,
drag it into the project, and choose Embed & Sign in the target's General page. `cargo guipui` builds with whatever the project has.
It doesn't open a workspace, so it won't build with CocoaPods.

Without opening Xcode, a package of your own in `ios/Greeting` is these additions to `ios/App.xcodeproj/project.pbxproj`. The ids only have
to be like no other there:

```text
objects = {
    B00000000000000000000001 = {isa = XCLocalSwiftPackageReference; relativePath = Greeting; };
    B00000000000000000000002 = {isa = XCSwiftPackageProductDependency; productName = Greeting; };
    B00000000000000000000003 = {isa = PBXBuildFile; productRef = B00000000000000000000002; };

in the PBXFrameworksBuildPhase:    files = ( B00000000000000000000003, );
in the PBXNativeTarget:            packageProductDependencies = ( B00000000000000000000002, );
in the PBXProject:                 packageReferences = ( B00000000000000000000001, );
```

**Android.** Add it to `dependencies` in `android/app/build.gradle.kts`, and `import` it in Kotlin:

```kotlin
dependencies {
    implementation("com.google.zxing:core:3.5.4")
}
```

**A Rust crate** goes in `Cargo.toml` as always, also one that builds C or C++ of its own: both projects tell it which compiler to use. For
only one phone, put it under `[target.'cfg(target_os = "ios")'.dependencies]`, or `"android"`.

## Permission

A phone asks its owner before an application has the camera, the microphone, a face or where they are, and first wants to be told why.

On an iPhone, say so in `ios/App/Info.plist`. Without the right key the application is closed the moment it asks:

```xml
<key>NSCameraUsageDescription</key>
<string>Reads the code on a card.</string>
```

On Android, name it in `android/app/src/main/AndroidManifest.xml`, and ask while it runs:

```xml
<uses-permission android:name="android.permission.CAMERA" />
```

```kotlin
fun MainActivity.addCalls() {
    var waiting: Call? = null
    val asking = registerForActivityResult(ActivityResultContracts.RequestPermission()) { allowed ->
        waiting?.run { if (allowed) answer() else fail("the camera isn't allowed") }
        waiting = null
    }
    Guipui.on("camera") { call ->
        waiting?.fail("it was asked for again")
        waiting = call
        asking.launch(Manifest.permission.CAMERA)
    }
}
```

## Views of the system's own

A page of the web, a map or what a camera sees is a view that the phone, or the Mac, already has. Give it room with `native`:

```rust,ignore
native("web", "https://example.com")
    .key("page")
    .label("The shop's page")
    .on_told("title", |title| Message::Title(title.text().into_owned()))
    .child(text("The page is on your phone"))
```

What's in it, here the text, is shown instead where nothing makes such a view, as on Windows and Linux and in a test. `addCalls` in `Calls.swift` says what makes the view:

```swift
Guipui.view("web") { view in
    let page = WKWebView()
    view.scrolls = page.scrollView
    view.onData { page.load(URLRequest(url: URL(string: String(decoding: $0, as: UTF8.self))!)) }
    view.on("reload") { call in
        page.reload()
        call.answer()
    }
    view.keep(page.observe(\.title) { page, _ in
        MainActor.assumeIsolated { view.tell("title", page.title ?? "") }
    })
    return page
}
```

And in `Calls.kt`:

```kotlin
Guipui.view("web") { view ->
    val page = WebView(view.context)
    page.webViewClient = WebViewClient()
    page.webChromeClient = object : WebChromeClient() {
        override fun onReceivedTitle(web: WebView, title: String) = view.tell("title", title)
    }
    view.scrolls = page
    view.onData { page.loadUrl(it.decodeToString()) }
    view.on("reload") { call ->
        page.reload()
        call.answer()
    }
    view.onBack { page.canGoBack().also { if (it) page.goBack() } }
    page
}
```

- `onData` hears what the element is given, at first and whenever that changes. The view stays the same one for as long as its
  element does, so give it a `key` if it can move about.
- `self.handle.call_view("page", "reload", "", ..)` asks something of the one view with that key, as `call` does of the application.
- `onShown` is told as it comes into sight and goes out of it, and `onGone` as its element goes. Stop a camera or a video in both.
- **What's over it** is drawn over it: a dialog dims it, corners round it, and a button can be on it. It moves with what it's in, and can
  be made larger or smaller, but not turned.
- **The screen's edges** are guipui's to keep clear of, for a view as for anything else in the interface. An iPhone's safe area is always
  empty inside one, so pad around the element if it reaches an edge.
- **Touches** are for whichever of the two they begin on. A drag on a view is for what it says `scrolls`, for as long as that can go that
  way, then for what the element is in. With `takesDrags`, every drag is the view's own, as for a map.
  While what it's in still glides from a flick, a finger put down on a view stops that, and the view doesn't hear of it.
- **Typing** goes to whichever has the focus, and the keyboard passes between them.
- **Back on Android** closes what's open over the view, then asks its `onBack`, then does what it does without one.
- In a `list`, a view goes as its row is scrolled well out of sight, and another is made as it comes back. Keep what matters in Rust.
- For a test, `ui.set_natives(true)` and then `ui.native_views()` says which there are and where, and `ui.native_told(..)` speaks for one.
  `Called::view` is the key of the view that a call was for.

In an Android emulator, which can't blend them, a view is cut out with square corners, and is black behind a dialog.
[`examples/native-views`](../examples/native-views) shows a page, a map and a camera on both, and the page on a Mac.

### On a Mac

The view is made in Rust with [`objc2`](https://docs.rs/objc2). Say what makes it before the application is run:

```rust,ignore
use guipui_window::mac_view::{Call, MacView, Teller, mac_view};

struct Page(Retained<WKWebView>);

impl MacView for Page {
    fn view(&self) -> &NSView {
        &self.0
    }

    fn given(&mut self, address: &Data) {
        load(&self.0, &address.text());
    }

    fn asked(&mut self, call: Call) {
        if call.name == "reload" {
            unsafe { self.0.reload() };
            call.answer("");
        }
    }
}

mac_view("web", |main, _teller| Page(unsafe { WKWebView::new(main) }));
```

- `given`, `asked` and `shown` are `onData`, `on(name)` and `onShown`, and `Drop` is `onGone`. `teller.tell("title", title)` is `view.tell`.
- Keep a `Call` to answer it later, from any thread. One let go of is answered with `NativeError::Missing`.
- Each window has its own. `call_view` asks the first view with that key, the main window's before the others'.
- Tab goes into a view as into any other control, and out at its end, if `view()` itself takes the keyboard. Cmd with X, C, V, A and Z
  work in it without an Edit menu.
- The wheel is for what the element is in wherever the view passes it on, as most that don't scroll do. A `WKWebView` keeps it, even at its
  page's end.
- A window drawn without a GPU shows what's in the element.
- On a [`Panel`](guide.md#panels) it isn't shown, and its place is empty.

## On a desk, and in a test

On a desk every call is answered with `NativeError::Missing`, except one to a [view on a Mac](#on-a-mac). In a test, `Bench::called` is what was asked for,
`Bench::answer` answers it, and `Bench::tell` says what `Guipui.tell` would. [`examples/native-calls`](../examples/native-calls) shares, unlocks with a face or a finger, picks a photo and
shows a screen of its own on both.
