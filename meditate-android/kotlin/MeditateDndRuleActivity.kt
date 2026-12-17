// Where a tap on the "Meditate" rule in Android's Do Not Disturb
// settings lands (#35). Android needs a target for it; NativeActivity
// itself would start a second screen inside Settings' task, and a new
// screen ends the running session. This one only brings the app's own
// task forward, as the notification tap does, and closes.

package io.github.janekbt.Meditate

import android.app.Activity
import android.content.Intent
import android.os.Bundle

class MeditateDndRuleActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        MeditateSessionService.appLaunch(this, Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)?.let { startActivity(it) }
        finish()
    }
}
