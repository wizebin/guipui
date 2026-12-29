# On a phone

An application made with guipui runs on iPhones and on Android as an application of its own, from the same code as its
window on a desk. `cargo guipui` makes what each phone needs, and runs it there.

## Beginning

```sh
cargo install --git https://github.com/wizebin/guipui cargo-guipui
cargo guipui new card-game
cd card-game
cargo run                   # a window here
cargo guipui run ios        # the simulator
cargo guipui run android    # a phone that's plugged in, or an emulator that's open
```

For an application you already have, `cargo guipui add ios` and `cargo guipui add android` make only the phone's part.

What each needs:

- **iPhone**: a Mac with Xcode 16 or later, and `rustup target add aarch64-apple-ios aarch64-apple-ios-sim`.
- **Android**: Android Studio, or its command line tools, with NDK 28.2.13676358, Java 17 or later, and
  `rustup target add aarch64-linux-android`.

## What it makes

```text
card-game/
  src/lib.rs      the application, with `pub fn run()`
  src/main.rs     calls it on a desk
  ios/            an ordinary Xcode project
  android/        an ordinary Gradle project
```

They're yours to change, and nothing writes over them later. Open `ios/App.xcodeproj` in Xcode or `android/` in Android
Studio and press Run, and the Rust is built as part of it. Swift files put in `ios/App` and Kotlin beside `MainActivity.kt`
are built with the rest. `Guipui.swift` and `Guipui.kt` are guipui's own side of them, and so best left as they are.

A phone starts the application from one line in `lib.rs`:

```rust,ignore
#[cfg(any(target_os = "ios", target_os = "android"))]
guipui_window::phone_main!(run);
```

The name under the icon, the version and the id are in `ios/App/App.xcconfig` and `Info.plist`, and in
`android/app/build.gradle.kts` and `AndroidManifest.xml`. The icons are `ios/App/Assets.xcassets` and
`android/app/src/main/res/drawable/icon.xml`.

## The edges of the screen

A phone draws its clock over the top of the screen, and a bar over the bottom. The interface stays clear of both, with
`Window::background` behind them. When the colours change, tell the window, and the clock is written in black or white to suit:

```rust,ignore
handle.request(Request::Background(theme.background));
```

To draw under them, set `Window::fills_edges`. The whole screen is then the interface's, and what has to be clear of them says
so. `safe_area` is for a whole page, and `safe_edges` for a part that's at some of the edges. The background goes on the
outside, so it's drawn under the clock:

```rust,ignore
column()
    .fill()
    .child(safe_edges(&[Edge::Top], heading).background(theme.accent))
    .child(page.expand(1))
    .child(safe_edges(&[Edge::Bottom], tabs).background(theme.surface))
```

They're at the sides as well: of a phone that's turned, and of an iPhone Duo, whose clock and camera have a strip of their own. Keep
the middle of the page clear with `safe_edges(&[Edge::Left, Edge::Right], ..)`. On a Duo an application built with Xcode 27.0 ends
beside the strip, and one built with 27.1 or later has it to draw on.

### A title and tabs

`bars` puts a title, the way back and tabs around a page, all clear of the edges:

```rust
let props = BarsProps {
    leading: vec![BarItem::new("Back", Icon::Left, Message::Back)],
    tabs: vec![
        BarItem::new("Notes", Icon::List, Message::Go(Place::Notes)),
        BarItem::new("Saved", Icon::Star, Message::Go(Place::Saved)),
    ],
    chosen: Some(0),
    ..BarsProps::new("Notes")
};
bars(props, page)
```

The tabs are under the page on most phones. On an iPhone Duo they go in the strip beside it with the buttons, under the clock, as
long as there's room. Where the clock is in a corner, as when one is unfolded, the title goes beside it. `bars` has no background, and takes its colours from the theme that's provided over it. For a strip of your own, `cx.whole_screen().covered` is where the clock is, from iOS 27.1 on. It can be empty even
there, so don't count on it. iOS blurs what's
drawn behind the clock, so keep lines and words from crossing it.

For anything else, `cx.safe_area()` gives a component the four distances. They're zero on a desk, and where the interface
doesn't fill the edges, so the same code is right everywhere. Menus and other floating things stay clear of them by themselves.

## The keyboard

It opens when a text field has the focus. The interface is made shorter while it's there, and the field that's typed in is
scrolled to where it can be seen, so there's nothing to do. `cx.safe_area()` never counts it.

Suggestions, corrections and capitals are the system's own. A `.password()` field has none of them, nor
does a `.verbatim()` one, as for an address, a code, or a password that's being shown.

## Going back

Android's Back closes what's open over the rest first: a menu, a dialog, or whatever has an `.on_back(..)`. After that it goes over
the pages of an application that says where it is with `App::address`, as a browser's does, and `App::link` is told of each. On
the first page it leaves. An iPhone has no such button, so give a page one of its own.

## Being left

`App::showing` says when the application is left and come back to. A phone can end one that's been left at any time and says
nothing of it, so save as things change, or then at the latest.

## Links into it

`Request::Visit` opens a page or a letter. To be opened by links of your own, set `Window::scheme` and say so to the system.
In `ios/App/Info.plist`:

```xml
<key>CFBundleURLTypes</key>
<array>
    <dict>
        <key>CFBundleURLSchemes</key>
        <array><string>cardgame</string></array>
    </dict>
</array>
```

And in the `<activity>` of `AndroidManifest.xml`:

```xml
<intent-filter>
    <action android:name="android.intent.action.VIEW" />
    <category android:name="android.intent.category.DEFAULT" />
    <category android:name="android.intent.category.BROWSABLE" />
    <data android:scheme="cardgame" />
</intent-filter>
```

`App::link` is told, whether it was open or not.

## Swift and Kotlin

What guipui has no word for, an application does in Swift and in Kotlin, and asks for from Rust by name:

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

For news that nobody asked for, such as the battery's, hear a name in Rust and tell it from either:

```rust,ignore
handle.hear("battery", |level| Message::Battery(level.text().into_owned()));
```

```swift
Guipui.tell("battery", "80")
```

On a desk every call is answered with `NativeError::Missing`. In a test, `Bench::called` is what was asked for, and
`Bench::answer` answers it. [`examples/native-calls`](../examples/native-calls) shares, unlocks with a face or a finger, picks a photo and
shows a screen of its own on both.

## Screen readers

VoiceOver and TalkBack read the interface without any setup. [accessibility.md](accessibility.md) says what to tell them,
and how to try it.

## On a real iPhone

It has to be signed by your Apple team. Put the team's ten letters in `App.xcconfig`, or give them:

```sh
xcrun devicectl list devices
cargo guipui run ios --release --device "My iPhone" --team ABCDE12345
```

An application that's new to the phone may need its developer trusted, in Settings under General and then VPN & Device
Management.

## To give to others

```sh
cargo guipui build ios --release --team ABCDE12345
cargo guipui build android --release
```

For the App Store, use Product and then Archive in Xcode. For Google Play, make a key with `keytool`, name it in
`android/keystore.properties` with `storeFile`, `storePassword`, `keyAlias` and `keyPassword`, and run
`./gradlew bundleRelease` in `android/`. Keep the key and that file out of git, and somewhere safe: without the key there are no
more updates.

## What's different there

- There's one window. `App::windows`, the tray, native menus and `Window`'s sizes and places do nothing.
- `Dialog` can't ask for a file yet: it answers that nothing was chosen.
- The clipboard holds text. An iPhone may ask before it's read.
- Game controllers aren't looked for.
- An Android emulator is drawn on with OpenGL, and a phone with Vulkan where it has it.
