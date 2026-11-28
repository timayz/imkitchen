# sparkling-picture

Custom Sparkling Method: the user chooses one picture with the photo picker
of the system (see also `../secure-store`, `../keep-awake` and
`../timer-alarm`). The app gives a recipe its picture with it
(`src/lib/picture.ts`).

`Picture.choose({maxSize, quality})` answers `chosen = false` when the user
left the picker without choosing, and otherwise the picture as a JPEG in
base64 (`base64`, `mimeType`, `width`, `height`): upright, scaled down to
`maxSize` on its longest side when it is larger, at `quality` (1 to 100).
The page uploads the bytes itself: the Lynx `fetch` takes an `ArrayBuffer`
as a body.

Both pickers run outside the app and hand back the one picture that was
chosen, so no permission over the photo library is asked for and none is
declared. The published `sparkling-media` was not used for that reason: its
iOS picker asks for the whole library, and its Android side is an interface
the host is left to implement.

- Android: `PictureChooserActivity`, a see-through activity of the package,
  opens the photo picker (`ACTION_PICK_IMAGES`, Android 13 and later) or the
  document picker before it, and is handed the answer; `Pictures` reads it
  (EXIF orientation applied). The method is registered in
  `SparklingApplication.kt`.
- iOS: `PHPickerViewController` (iOS 14 and later), presented from the view
  controller in front. Auto-registered (a direct `PipeMethod` subclass); pod
  `ios/Sparkling-Picture.podspec`. Built by the `Mobile` workflow only.

Linked into the app with `npm install ./methods/picture` + `npm run autolink`.
