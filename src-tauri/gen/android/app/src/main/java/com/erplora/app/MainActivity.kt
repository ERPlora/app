package com.erplora.app

import android.content.Intent
import android.net.wifi.WifiManager
import android.os.Bundle
import android.view.View
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import com.erplora.android.AutofillOptOut
import com.erplora.android.BackToBackground
import com.erplora.android.BlankWindowRescue
import com.erplora.android.HiddenNavigationBar
import com.erplora.android.NoticeTaps
import com.erplora.android.ScreenOn
import com.erplora.android.SystemBarInsets

class MainActivity : TauriActivity() {
  /**
   * Android's Wi-Fi drops broadcast and multicast frames unless the app holds this lock, and that
   * is how printers answer the app's search: mDNS with multicast, and a Zywell network module
   * (Iggual) with a broadcast that tells its MAC, by which the app follows a printer the router
   * moved. Held while the activity lives; `null` without Wi-Fi.
   */
  private var printerAnswers: WifiManager.MulticastLock? = null

  /**
   * Reserve the status bar and the cutout before anything is drawn.
   *
   * `enableEdgeToEdge()` only asks for the window to extend behind the system bars; without
   * reserving the strip they sit on, the window's content starts at the physical top of the screen
   * and every page loaded inside it — the sign-in page the SaaS serves, the till, a module — paints
   * over the clock.
   *
   * The padding goes on the activity's content view, which is the WebView's container: it is
   * already there at this point (the WebView is not — the Rust side creates it later, during
   * `Rust.onActivityCreate`), it survives the container being handed a different child, and its
   * transparent background lets the reserved strip show the `DayNight` window background instead
   * of the WebView's opaque white.
   */
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    ScreenOn.apply(window::addFlags)
    SystemBarInsets.applyPadding(findViewById<View>(android.R.id.content))
    BackToBackground.install(onBackPressedDispatcher) { moveTaskToBack(true) }
    printerAnswers = applicationContext.getSystemService(WifiManager::class.java)
      ?.createMulticastLock("erplora-printers")
      ?.apply {
        setReferenceCounted(false)
        acquire()
      }
  }

  /** A window that never paints its first page is restarted ([BlankWindowRescue]). */
  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    BlankWindowRescue.watch(this, webView)
  }

  /**
   * The first moment the window knows whether its navigation bar has buttons, and Android shows the
   * bar again whenever another window takes the focus.
   */
  override fun onWindowFocusChanged(hasFocus: Boolean) {
    super.onWindowFocusChanged(hasFocus)
    if (hasFocus) HiddenNavigationBar.hide(window)
  }

  override fun onDestroy() {
    printerAnswers?.release()
    super.onDestroy()
  }

  /**
   * No autofill for the window (app#15). The WebView takes its `AutofillManager` from this
   * activity; without one, the hub's forms — customers' e-mails and notes — never reach Android's
   * autofill service, which would offer to save them as a password. See [AutofillOptOut].
   */
  override fun getSystemService(name: String): Any? =
    AutofillOptOut.systemService(name) { super.getSystemService(it) }

  /**
   * A tap on a notice while the task is alive. When the system had killed the process,
   * the activity comes back with its old launcher intent and the tap arrives here — before the
   * WebView, and so before any plugin, exists: nobody else would hear it. The box keeps it until the
   * page claims it; once the page listens, the notification plugin delivers the taps itself.
   */
  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    NoticeTaps.newIntent(this, intent)
  }
}
