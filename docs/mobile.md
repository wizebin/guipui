# On a phone

An application made with guipui runs on iPhones and on Android as an application of its own, from the same code as its
window on a desk. `cargo guipui` makes what each phone needs, and runs it there.

## Beginning

```sh
cargo install --git https://github.com/wizebin/guipui --tag v0.17.0 cargo-guipui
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

`cargo guipui doctor` looks for all of it, and says how to get what's missing.

## What it makes

```text
card-game/
  src/lib.rs      the application, with `pub fn run()`
  src/main.rs     calls it on a desk
  ios/            an ordinary Xcode project
  android/        an ordinary Gradle project
```

They're yours to change, and nothing writes over them later, but for the three files below. Open `ios/App.xcodeproj` in Xcode or
`android/` in Android Studio and press Run, and the Rust is built as part of it. Swift files put in `ios/App` and Kotlin beside
`MainActivity.kt` are built with the rest.

`Guipui.swift`, `Guipui.h` and `Guipui.kt` are the only ones that are guipui's. They go with its version, so after changing that in
`Cargo.toml`, install the same `cargo-guipui` and have it renew them. Whatever was changed in them is lost. Nothing else is touched, but it says what a new project's build has that yours doesn't:

```sh
cargo install --git https://github.com/wizebin/guipui --tag v0.17.0 cargo-guipui
cargo guipui update
```

Give the tag that your `Cargo.toml` has. An application whose files are from another version than its guipui says so in the log as it
starts.

A phone starts the application from one line in `lib.rs`:

```rust,ignore
#[cfg(any(target_os = "ios", target_os = "android"))]
guipui_window::phone_main!(run);
```

The name under the icon, the version and the id are in `ios/App/App.xcconfig` and `Info.plist`, and in
`android/app/build.gradle.kts` and `AndroidManifest.xml`. The icons are `ios/App/Assets.xcassets` and
`android/app/src/main/res/drawable/icon.xml`.

For an icon that's a picture, on an iPhone put a PNG of 1024 by 1024, with nothing see-through in it, into
`AppIcon.appiconset`, and its name as the `filename` in the `Contents.json` there. On Android put it in `res/drawable-nodpi` as
`picture.png`, and have `icon.xml` hold only
`<bitmap xmlns:android="http://schemas.android.com/apk/res/android" android:src="@drawable/picture" />`.

## The edges of the screen

A phone draws its clock over the top of the screen, and a bar over the bottom. The interface stays clear of both, with
`Window::background` behind them. When the colours change, tell the window, and the clock is written in black or white to suit:

```rust,ignore
handle.request(Request::Background(theme.background));
```

To draw under them, set `Window::fills_edges`. The whole screen is then the interface's, and what has to be clear of them says
so. `safe_area` is for a whole page, and `safe_edges` for a part that's at some of the edges, each a `guipui::geometry::Edge`. The background goes on the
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

`bars` puts a title, the way back and tabs around a page, all clear of the edges. The window has to have `fills_edges`:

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

The tabs are under the page on most phones. On an iPhone Duo they go in a strip beside it with the buttons, under the clock, folded or
not, as long as there's room. Unfolded and upright, the clock is short enough for a bar beside it. `bars` has no background, and
takes its colours from the theme that's provided over it. For a strip of your own, `cx.whole_screen().covered` is where the clock is,
from iOS 27.1 on. It can be empty even there, so don't count on it. iOS blurs what's drawn behind the clock, so keep lines and words
from crossing it.

For anything else, `cx.safe_area()` gives a component the four distances, and `cx.safe_screen()` the size of what's left inside them. An iPhone Duo's clock is counted at the side, open as well as
folded, unless it's held upright. They're zero on a desk, and where the interface doesn't fill the edges, so the same code is right
everywhere. Menus and other floating things stay clear of them by themselves.

**A page that scrolls under the clock** has the room for it in the scroll's own padding, which also keeps what's brought into view from
stopping behind a tab bar. `fade_edges` fades it out on the way, so the clock can be read:

```rust
let safe = cx.safe_area();
let around = Insets { top: safe.top, bottom: safe.bottom + TAB_BAR, ..Insets::ZERO };
fade_edges(Insets { bottom: 0.0, ..safe }, scroll().fill().padding(around).children(cards))
```

`guipui_widgets::pages` has the pages of a tab bar follow a finger, as the guide's "Swipes" says.

**The clock** is black or white by whichever shows on `Window::background`. Where that isn't what's under it, as with a picture,
`Request::Clock(Clock::White)` says so.

## The keyboard

It opens when a text field has the focus. The interface is made shorter while it's there, and the field that's typed in is
scrolled to where it can be seen, so there's nothing to do. `cx.safe_area()` never counts it.

`.keyboard(Keyboard::Number)` on a field opens one with only digits, and there's `Decimal`, `Phone`, `Email` and `Web`.

Suggestions, corrections and capitals are the system's own. A `.password()` field has none of them, nor
does a `.verbatim()` one, as for an address, a code, or a password that's being shown.

## Going back

Android's Back closes what's open over the rest first: a menu, a dialog, or whatever has an `.on_back(..)`. After that it goes over
the pages of an application that says where it is with `App::address`, as a browser's does, and `App::link` is told of each. On
the first page it leaves. An iPhone has no such button, so give a page one of its own.

That button only has to show the page before, as by setting the same state. Going to the page you came from counts as going back, and
isn't one more step for Android's Back. Something with only a list and what's opened from it can do without `address`: give what's
opened an `.on_back(Message::Close)`.

## Being left

`App::showing` says when the application is left and come back to. A phone can end one that's been left at any time and says
nothing of it, so save as things change, or then at the latest.

`Store` keeps it, on a phone as on a desk and a web page, and [the guide](guide.md#keep-something-for-next-time) has more of it:

```rust,ignore
let store = Store::own("com.example.card-game").unwrap_or_else(|_| Store::in_memory());
run_app(window, |handle, _window| CardGame::new(store, handle))
```

For more than words, `folder::own_folder` gives a folder.

## Letting a finger feel it

```rust
self.handle.request(Request::Buzz(Buzz::Tap));
```

There's `Tick`, `Tap`, `Bump`, `Thud`, `Success`, `Warning` and `Failure`. Each is the system's own, so it needs no permission, and does
nothing for someone who has turned them off. An older Android has no `Success` or `Failure`, and leaves them out. It works on a page in
Android's browsers too, and does nothing elsewhere. In a test, `Bench::requests` has them.

## Playing while it's locked

An iPhone stops an application soon after it's left or the phone is locked, unless it's playing something. For that, make its sound
with `Sounds::for_media()`, don't `rest` it in `App::showing`, and have `ios/App/Info.plist` say so:

```xml
<key>UIBackgroundModes</key>
<array>
	<string>audio</string>
</array>
```

It's stopped a few seconds after the last sound ends, so a pause between two that belong together has to be part of a `stream`.
The system's own voices, `AVSpeechSynthesizer`, are for Swift to call, and share this session. The buttons on the lock screen are Swift's
too, with `MPRemoteCommandCenter`: [native.md](native.md) has how the two talk. On Android, going on for long takes a foreground service in
Kotlin, which guipui doesn't make.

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

What guipui has no word for, an application does in Swift and in Kotlin. [native.md](native.md) has how to call them, what goes across,
how to use a library made for the phone, and how to put a map, a camera or a page of the web in the interface.

## Trying it in a test

To see that nothing's under the clock or the bar, give a `Bench` some of a phone's:

```rust,ignore
bench.ui.set_safe_area(Insets { top: 59.0, bottom: 34.0, ..Insets::default() });
bench.settle();
```

A `Bench` runs all of the Rust, calls included. To press what's on a phone from outside, XCUITest and Android's UI Automator find
elements by the names and labels a screen reader has. With XCUITest press the keyboard's own keys, `app.keyboards.keys["a"].tap()`: its
`typeText` looks for a field of the system's, and there is none. Just after it opens, Android's tools may see
nothing yet. Ask again.

## Screen readers

VoiceOver and TalkBack read the interface without any setup. [accessibility.md](accessibility.md) says what to tell them,
and how to try it.

## On a real iPhone

It has to be signed by your Apple team. Put the team's ten letters in `App.xcconfig`, or give them:

```sh
xcrun devicectl list devices
cargo guipui run ios --release --device "My iPhone" --team ABCDE12345
```

Without a team it's built for the simulator only.

An application that's new to the phone may need its developer trusted, in Settings under General and then VPN & Device
Management.

## To give to others

```sh
cargo guipui build ios --release --team ABCDE12345
cargo guipui build android --release
```

The Android one is only signed if you've given it a key, as below. `cargo guipui run android --release` needs none: it uses the one
Android's tools keep on this computer for trying things out. A phone takes an update only from the key it had, so going from that
to your own means removing the application, with what it kept.

For the App Store, use Product and then Archive in Xcode. For Google Play, make a key with `keytool`, name it in
`android/keystore.properties` with `storeFile`, `storePassword`, `keyAlias` and `keyPassword`, and run
`./gradlew bundleRelease` in `android/`. Keep the key and that file out of git, and somewhere safe: without the key there are no
more updates.

## What's different there

- There's one window. `App::windows`, the tray, native menus and `Window`'s sizes and places do nothing.
- `Dialog` can't ask for a file yet: it answers that nothing was chosen.
- The clipboard holds text. An iPhone may ask before it's read.
- An Android emulator, and a phone without Vulkan, are drawn on by the CPU. What the GPU draws, such as a scene, doesn't show there.
