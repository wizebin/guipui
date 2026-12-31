# Shipping a Mac application

`cargo run` starts a program. What people open from Finder is an application: a folder that ends in `.app`, with the program in it,
its icon, its name and a signature. `cargo guipui` puts one together.

```sh
cargo install --git https://github.com/wizebin/guipui --tag v0.9.0 cargo-guipui
cargo guipui add mac --id com.example.cardgame   # makes the mac folder, which `cargo guipui new` does too
cargo guipui run mac                             # starts it from its .app
cargo guipui build mac --release                 # makes one to keep, and says where it is
```

It needs a Mac with Apple's tools, which `xcode-select --install` gets.

## What's in it

| | |
| --- | --- |
| `mac/Info.plist` | What it's called, its id, the oldest macOS it's for, and anything else you add. |
| `mac/icon.png` | Its icon, 1024 by 1024. An `icon.icns` there is used in place of it. |
| `mac/entitlements.plist` | What it's allowed, if there is one. |
| `shipped` | Files that go along with it, for `handle.load` and pictures. |

They're yours to change, and nothing writes over them.

- The version comes from `Cargo.toml`, unless `Info.plist` says one.
- `CFBundleExecutable` is the program to build, for a package with several.
- Leave room around the picture in an icon, as other Mac icons do: the one it begins with fills 824 of the 1024.
- macOS stops an application that uses the microphone, the camera and the like with no reason given. Say why in `Info.plist`, as with
  `NSMicrophoneUsageDescription`.
- For [links into it](guide.md#links-into-it), add `CFBundleURLTypes`.
- One that lives in the menu bar or is a dock has `LSUIElement` set to true there as well as `in_dock: false`, or its icon is seen in the
  Dock as it starts.

## Giving it to others

What `build mac` makes is signed for the Mac it's made on. Another Mac won't open it until it's signed by someone Apple knows, and Apple has
looked it over, which it calls notarizing. That takes a paid Apple developer account and a **Developer ID Application** certificate, from
Xcode's Settings, Accounts, Manage Certificates.

Keep the account's password in the keychain once. It's an app-specific one, from [account.apple.com](https://account.apple.com):

```sh
xcrun notarytool store-credentials my-account --apple-id you@example.com --team-id ABCDE12345
```

Then:

```sh
cargo guipui build mac --release --universal \
    --sign "Developer ID Application: Your Name (ABCDE12345)" --notarize my-account
```

- `--universal` is for Macs with Intel's chips too. It builds everything twice, and the program is twice the size. It needs
  `rustup target add aarch64-apple-darwin x86_64-apple-darwin`.
- `security find-identity -v -p codesigning` lists what you can sign with.
- Notarizing takes some minutes. If Apple turns it down, what it printed has an id, and `xcrun notarytool log <id> --keychain-profile my-account`
  says why.
- To send it, `ditto -c -k --keepParent "Card game.app" card-game.zip` keeps the signature as it is. Other ways of zipping can break it.

## By hand

```text
Card game.app/
  Contents/
    Info.plist
    MacOS/card-game        what cargo built, by the name in CFBundleExecutable
    Resources/icon.icns    by the name in CFBundleIconFile
    Resources/shipped/
```

Then `codesign --force --sign - "Card game.app"`. Sign last, as a change after that breaks it.
