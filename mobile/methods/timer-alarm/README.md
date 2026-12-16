# sparkling-timer-alarm

Custom Sparkling Method behind the cooking screen's step timer: the countdown
itself is JavaScript, but the *ring* goes through the OS so it still happens
when the screen is off, the app is in the background, or the process was
killed. Same layout as `../keep-awake` (hand-written against the Sparkling IDL
annotations; `sparkling-method-cli codegen` 2.0.1 emits broken stubs).

- `TimerAlarm.schedule({id, at, title, body})` → `{scheduled, exact, notifications}`:
  ring at `at` (epoch milliseconds); the same `id` replaces a pending alarm.
- `TimerAlarm.cancel({id})` → `{ok}`.
- `TimerAlarm.allow()` → `{opened}`, Android only: shows the setting of the
  system where the app is let set exact alarms; `opened` is false when it
  already may.

Android (`app.imkitchen.timeralarm`): `AlarmManager.setAlarmClock` (the one
alarm kind Doze and app-standby never defer; `setExactAndAllowWhileIdle` rang
late on a dozing phone) → `TimerAlarmReceiver` → a `cooking_timer` channel
notification with the app's own bell, insistent until dismissed
(`TimerAlarms.kt`). The bell is `res/raw/cooking_timer.wav`, rendered by
`scripts/timer-sound.mjs` (`npm run sound`) for both platforms; a channel's
sound is fixed at creation, so changing it means a new channel id and
deleting the retired one. The library manifest adds
`POST_NOTIFICATIONS` (asked at runtime on the first schedule),
and `SCHEDULE_EXACT_ALARM`. Not `USE_EXACT_ALARM`, which is given at once:
Google Play keeps it for an app whose core is an alarm clock, a timer or a
calendar (#999). From Android 14 on a new install does not have the
permission: the person gives it in the settings ("Alarms & reminders"),
which `TimerAlarm.allow` shows. While `canScheduleExactAlarms()` is false
the alarm is set inexact (`exact: false` in the result) and may ring a few
minutes late in Doze; the cooking screen says so and sets it again once the
person is back. Registered in `SparklingApplication.kt`. Alarms do not survive a reboot.

iOS (`TimerAlarmMethods.swift`): `UNUserNotificationCenter` time-interval
request with the same bell (`ios/Sounds/cooking_timer.wav`, copied into the
app bundle by the podspec's `resources`); the first schedule prompts for permission.
`TimerAlarmCenter` is set as the center's delegate so the notification is
still shown and audible while the app is in the foreground. Auto-registered
(direct `PipeMethod` subclasses); pod `ios/Sparkling-TimerAlarm.podspec`.
Built by the `Mobile` workflow only.

Linked into the app with `npm install ./methods/timer-alarm` + `npm run autolink`.
