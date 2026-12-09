#!/usr/bin/env python3
"""Configures Tauri's generated Android project for XMedia:
1. Enables android:usesCleartextTraffic="true" for loopback/LAN servers.
2. Generates full-bleed Adaptive Vector Icons + fallback mipmaps for all 4 app icon variants.
3. Replaces .MainActivity's single LAUNCHER filter with 4 <activity-alias> entries.
4. Enhances MainActivity.kt with runtime TaskDescription + onStop() launcher alias switching.
"""

from __future__ import annotations

import argparse
import os
import pathlib
import re
import shutil
import xml.etree.ElementTree as ET

ANDROID_NS = "http://schemas.android.com/apk/res/android"
TOOLS_NS = "http://schemas.android.com/tools"
ET.register_namespace("android", ANDROID_NS)
ET.register_namespace("tools", TOOLS_NS)

LEFT_WING_PATH = (
    "M 244 268 L 346 268 C 364 268, 381 277, 391 292 L 492 486 "
    "C 500 502, 500 522, 492 538 L 391 732 C 381 747, 364 756, 346 756 "
    "L 244 756 C 217 756, 202 725, 217 703 L 336 512 L 217 321 "
    "C 202 299, 217 268, 244 268 Z"
)
RIGHT_WING_PATH = (
    "M 780 268 C 807 268, 822 299, 807 321 L 688 512 L 807 703 "
    "C 822 725, 807 756, 780 756 L 678 756 C 660 756, 643 747, 633 732 "
    "L 532 538 C 524 522, 524 502, 532 486 L 633 292 "
    "C 643 277, 660 268, 678 268 Z"
)
MONOLITH_BACK_PATH = (
    "M 278 264 L 376 264 C 394 264, 411 273, 422 288 L 764 710 "
    "C 780 730, 766 760, 740 760 L 642 760 C 624 760, 607 751, 596 736 "
    "L 254 314 C 238 294, 252 264, 278 264 Z"
)
MONOLITH_FRONT_PATH = (
    "M 648 264 L 746 264 C 772 264, 786 294, 770 314 L 428 736 "
    "C 417 751, 400 760, 382 760 L 284 760 C 258 760, 244 730, 260 710 "
    "L 602 288 C 613 273, 630 264, 648 264 Z"
)

VARIANTS = [
    ("cobalt", ".LauncherCobalt", True),
    ("porcelain", ".LauncherPorcelain", False),
    ("obsidian", ".LauncherObsidian", False),
    ("monolith", ".LauncherMonolith", False),
]


def build_background_vector_xml(variant: str) -> str:
    if variant in ("cobalt", "monolith"):
        start_x, start_y, end_x, end_y = "153.6", "51.2", "870.4", "972.8"
        start_c, end_c = "#FF2260E6", "#FF0E3085"
    elif variant == "porcelain":
        start_x, start_y, end_x, end_y = "512", "0", "512", "1024"
        start_c, end_c = "#FFFFFFFF", "#FFEBF0F8"
    elif variant == "obsidian":
        start_x, start_y, end_x, end_y = "512", "0", "512", "1024"
        start_c, end_c = "#FF222836", "#FF0E1118"
    else:
        raise ValueError(f"Unknown icon variant: {variant}")

    return f"""<?xml version="1.0" encoding="utf-8"?>
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    xmlns:aapt="http://schemas.android.com/aapt"
    android:width="108dp"
    android:height="108dp"
    android:viewportWidth="1024"
    android:viewportHeight="1024">
    <path android:pathData="M0,0h1024v1024h-1024z">
        <aapt:attr name="android:fillColor">
            <gradient
                android:type="linear"
                android:startX="{start_x}"
                android:startY="{start_y}"
                android:endX="{end_x}"
                android:endY="{end_y}"
                android:startColor="{start_c}"
                android:endColor="{end_c}" />
        </aapt:attr>
    </path>
</vector>
"""


def build_foreground_vector_xml(variant: str) -> str:
    if variant == "cobalt":
        paths = f"""        <path
            android:fillColor="#FFFFFFFF"
            android:pathData="{LEFT_WING_PATH}" />
        <path android:pathData="{RIGHT_WING_PATH}">
            <aapt:attr name="android:fillColor">
                <gradient
                    android:type="linear"
                    android:startX="524"
                    android:startY="268"
                    android:endX="822"
                    android:endY="756"
                    android:startColor="#E6CBE8FF"
                    android:endColor="#9E93C5FD" />
            </aapt:attr>
        </path>"""
    elif variant == "porcelain":
        paths = f"""        <path android:pathData="{LEFT_WING_PATH}">
            <aapt:attr name="android:fillColor">
                <gradient
                    android:type="linear"
                    android:startX="232"
                    android:startY="268"
                    android:endX="470"
                    android:endY="756"
                    android:startColor="#FF2563EB"
                    android:endColor="#FF143EA8" />
            </aapt:attr>
        </path>
        <path android:pathData="{RIGHT_WING_PATH}">
            <aapt:attr name="android:fillColor">
                <gradient
                    android:type="linear"
                    android:startX="524"
                    android:startY="268"
                    android:endX="822"
                    android:endY="756"
                    android:startColor="#FF38BDF8"
                    android:endColor="#FF60A5FA" />
            </aapt:attr>
        </path>"""
    elif variant == "obsidian":
        paths = f"""        <path
            android:fillColor="#FFFFFFFF"
            android:pathData="{LEFT_WING_PATH}" />
        <path android:pathData="{RIGHT_WING_PATH}">
            <aapt:attr name="android:fillColor">
                <gradient
                    android:type="linear"
                    android:startX="524"
                    android:startY="268"
                    android:endX="822"
                    android:endY="756"
                    android:startColor="#FF60A5FA"
                    android:endColor="#FF2563EB" />
            </aapt:attr>
        </path>"""
    elif variant == "monolith":
        paths = f"""        <path android:pathData="{MONOLITH_BACK_PATH}">
            <aapt:attr name="android:fillColor">
                <gradient
                    android:type="linear"
                    android:startX="238"
                    android:startY="264"
                    android:endX="780"
                    android:endY="760"
                    android:startColor="#B8E0F2FE"
                    android:endColor="#7593C5FD" />
            </aapt:attr>
        </path>
        <path
            android:fillColor="#FFFFFFFF"
            android:pathData="{MONOLITH_FRONT_PATH}" />"""
    else:
        raise ValueError(f"Unknown icon variant: {variant}")

    return f"""<?xml version="1.0" encoding="utf-8"?>
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    xmlns:aapt="http://schemas.android.com/aapt"
    android:width="108dp"
    android:height="108dp"
    android:viewportWidth="1536"
    android:viewportHeight="1536">
    <group
        android:translateX="256"
        android:translateY="256">
{paths}
    </group>
</vector>
"""


def build_adaptive_icon_xml(variant: str) -> str:
    return f"""<?xml version="1.0" encoding="utf-8"?>
<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
    <background android:drawable="@drawable/ic_launcher_{variant}_background" />
    <foreground android:drawable="@drawable/ic_launcher_{variant}_foreground" />
</adaptive-icon>
"""


def write_icon_resources(main_dir: pathlib.Path, icons_dir: pathlib.Path) -> None:
    res_dir = main_dir / "res"
    drawable_v24 = res_dir / "drawable-v24"
    anydpi_v26 = res_dir / "mipmap-anydpi-v26"
    mipmap_mdpi = res_dir / "mipmap-mdpi"
    mipmap_xxxhdpi = res_dir / "mipmap-xxxhdpi"

    for d in (drawable_v24, anydpi_v26, mipmap_mdpi, mipmap_xxxhdpi):
        d.mkdir(parents=True, exist_ok=True)

    for variant, _, _ in VARIANTS:
        (drawable_v24 / f"ic_launcher_{variant}_background.xml").write_text(
            build_background_vector_xml(variant), encoding="utf-8"
        )
        (drawable_v24 / f"ic_launcher_{variant}_foreground.xml").write_text(
            build_foreground_vector_xml(variant), encoding="utf-8"
        )
        adaptive_xml = build_adaptive_icon_xml(variant)
        (anydpi_v26 / f"ic_launcher_{variant}.xml").write_text(adaptive_xml, encoding="utf-8")
        (anydpi_v26 / f"ic_launcher_{variant}_round.xml").write_text(
            adaptive_xml, encoding="utf-8"
        )

        png_src = icons_dir / "variants" / f"{variant}-128.png"
        if not png_src.is_file():
            raise FileNotFoundError(f"Missing variant PNG asset: {png_src}")
        for target_dir in (mipmap_mdpi, mipmap_xxxhdpi):
            shutil.copyfile(png_src, target_dir / f"ic_launcher_{variant}.png")
            shutil.copyfile(png_src, target_dir / f"ic_launcher_{variant}_round.png")


def attr_key(name: str) -> str:
    return f"{{{ANDROID_NS}}}{name}"


def is_launcher_intent_filter(elem: ET.Element) -> bool:
    if elem.tag != "intent-filter":
        return False
    categories = {
        c.attrib.get(attr_key("name"), "")
        for c in elem.findall("category")
    }
    return (
        "android.intent.category.LAUNCHER" in categories
        or "android.intent.category.LEANBACK_LAUNCHER" in categories
    )

def is_xmedia_open_with_filter(elem: ET.Element) -> bool:
    if elem.tag != "intent-filter":
        return False
    actions = {
        a.attrib.get(attr_key("name"), "")
        for a in elem.findall("action")
    }
    return bool(
        actions
        & {
            "android.intent.action.VIEW",
            "android.intent.action.SEND",
            "android.intent.action.SEND_MULTIPLE",
        }
    )


def build_open_with_intent_filters() -> list[ET.Element]:
    filters: list[ET.Element] = []

    # 1. Explicit media MIME types for ACTION_VIEW (books, comics, audio, video, archives).
    explicit_mimes = [
        "application/epub+zip",
        "application/pdf",
        "text/plain",
        "application/x-mobipocket-ebook",
        "application/vnd.amazon.ebook",
        "application/x-fictionbook+xml",
        "application/fb2+xml",
        "application/vnd.comicbook+zip",
        "application/x-cbz",
        "application/vnd.comicbook-rar",
        "application/x-cbr",
        "application/zip",
        "application/x-zip-compressed",
        "application/x-rar-compressed",
        "application/vnd.rar",
        "application/x-7z-compressed",
        "audio/*",
        "application/ogg",
        "video/*",
        "application/octet-stream",
    ]
    view_mime_filter = ET.Element("intent-filter")
    ET.SubElement(view_mime_filter, "action", {attr_key("name"): "android.intent.action.VIEW"})
    ET.SubElement(view_mime_filter, "category", {attr_key("name"): "android.intent.category.DEFAULT"})
    ET.SubElement(view_mime_filter, "category", {attr_key("name"): "android.intent.category.BROWSABLE"})
    ET.SubElement(view_mime_filter, "data", {attr_key("scheme"): "content"})
    ET.SubElement(view_mime_filter, "data", {attr_key("scheme"): "file"})
    for mime in explicit_mimes:
        ET.SubElement(view_mime_filter, "data", {attr_key("mimeType"): mime})
    filters.append(view_mime_filter)

    # 2. Catch-all "*/*" for Android "Open with -> More apps" (更多方式打开) and OEM file managers
    # that pass opaque content:// URIs or generic MIME types for .epub/.cbz/.azw3/.flac/.mkv files.
    view_any_filter = ET.Element("intent-filter")
    ET.SubElement(view_any_filter, "action", {attr_key("name"): "android.intent.action.VIEW"})
    ET.SubElement(view_any_filter, "category", {attr_key("name"): "android.intent.category.DEFAULT"})
    ET.SubElement(view_any_filter, "category", {attr_key("name"): "android.intent.category.BROWSABLE"})
    ET.SubElement(view_any_filter, "data", {attr_key("scheme"): "content"})
    ET.SubElement(view_any_filter, "data", {attr_key("scheme"): "file"})
    ET.SubElement(view_any_filter, "data", {attr_key("mimeType"): "*/*"})
    filters.append(view_any_filter)

    # 3. ACTION_SEND & ACTION_SEND_MULTIPLE so XMedia also appears in Android Share / 发送 sheets.
    for send_action in ("android.intent.action.SEND", "android.intent.action.SEND_MULTIPLE"):
        send_filter = ET.Element("intent-filter")
        ET.SubElement(send_filter, "action", {attr_key("name"): send_action})
        ET.SubElement(send_filter, "category", {attr_key("name"): "android.intent.category.DEFAULT"})
        ET.SubElement(send_filter, "data", {attr_key("mimeType"): "*/*"})
        filters.append(send_filter)

    return filters


def patch_android_manifest(manifest_path: pathlib.Path) -> None:
    tree = ET.parse(manifest_path)
    root = tree.getroot()
    app = root.find("application")
    if app is None:
        raise RuntimeError(f"Missing <application> element in {manifest_path}")

    app.set(attr_key("usesCleartextTraffic"), "true")
    app.set(attr_key("requestLegacyExternalStorage"), "true")
    app.set(attr_key("icon"), "@mipmap/ic_launcher_cobalt")
    app.set(attr_key("roundIcon"), "@mipmap/ic_launcher_cobalt_round")

    required_permissions: list[tuple[str, dict[str, str]]] = [
        ("android.permission.FOREGROUND_SERVICE", {}),
        ("android.permission.FOREGROUND_SERVICE_MEDIA_PLAYBACK", {}),
        ("android.permission.WAKE_LOCK", {}),
        ("android.permission.POST_NOTIFICATIONS", {}),
        (
            "android.permission.MANAGE_EXTERNAL_STORAGE",
            {f"{{{TOOLS_NS}}}ignore": "ScopedStorage"},
        ),
        ("android.permission.READ_EXTERNAL_STORAGE", {attr_key("maxSdkVersion"): "32"}),
        ("android.permission.WRITE_EXTERNAL_STORAGE", {attr_key("maxSdkVersion"): "29"}),
        ("android.permission.READ_MEDIA_AUDIO", {}),
        ("android.permission.READ_MEDIA_VIDEO", {}),
        ("android.permission.READ_MEDIA_IMAGES", {}),
    ]
    existing_permissions = {
        child.attrib.get(attr_key("name")): child
        for child in root.findall("uses-permission")
    }
    app_idx = list(root).index(app)
    for perm, extra_attrs in required_permissions:
        existing_el = existing_permissions.get(perm)
        if existing_el is None:
            attrs = {attr_key("name"): perm, **extra_attrs}
            perm_el = ET.Element("uses-permission", attrs)
            root.insert(app_idx, perm_el)
            app_idx += 1
        else:
            for k, v in extra_attrs.items():
                existing_el.set(k, v)

    has_media_service = any(
        child.tag == "service"
        and child.attrib.get(attr_key("name"), "").endswith("MediaPlaybackService")
        for child in list(app)
    )
    if not has_media_service:
        service_el = ET.Element(
            "service",
            {
                attr_key("name"): ".MediaPlaybackService",
                attr_key("exported"): "false",
                attr_key("foregroundServiceType"): "mediaPlayback",
            },
        )
        app.append(service_el)

    main_activity = None
    main_activity_idx = 0
    children = list(app)
    for idx, child in enumerate(children):
        if child.tag == "activity" and child.attrib.get(attr_key("name"), "").endswith(
            "MainActivity"
        ):
            main_activity = child
            main_activity_idx = idx
            break

    if main_activity is None:
        raise RuntimeError(f"Missing .MainActivity <activity> in {manifest_path}")

    main_target_name = main_activity.attrib[attr_key("name")]
    label_attr = main_activity.attrib.get(attr_key("label"), "@string/app_name")
    main_activity.set(attr_key("exported"), "true")
    main_activity.set(attr_key("launchMode"), "singleTask")

    required_config_changes = [
        "orientation",
        "keyboardHidden",
        "keyboard",
        "screenSize",
        "locale",
        "smallestScreenSize",
        "screenLayout",
        "uiMode",
    ]
    existing_cfg = [
        part.strip()
        for part in main_activity.attrib.get(attr_key("configChanges"), "").split("|")
        if part.strip()
    ]
    for flag in required_config_changes:
        if flag not in existing_cfg:
            existing_cfg.append(flag)
    main_activity.set(attr_key("configChanges"), "|".join(existing_cfg))
    main_activity.set(attr_key("windowSoftInputMode"), "adjustResize")

    for child in list(main_activity):
        if is_launcher_intent_filter(child) or is_xmedia_open_with_filter(child):
            main_activity.remove(child)

    for open_filter in build_open_with_intent_filters():
        main_activity.append(open_filter)

    alias_names = {suffix for _, suffix, _ in VARIANTS}
    for existing in list(app):
        if (
            existing.tag == "activity-alias"
            and existing.attrib.get(attr_key("name")) in alias_names
        ):
            app.remove(existing)

    insert_pos = list(app).index(main_activity) + 1 if main_activity in list(app) else main_activity_idx + 1
    for offset, (variant, alias_suffix, default_enabled) in enumerate(VARIANTS):
        alias_el = ET.Element(
            "activity-alias",
            {
                attr_key("name"): alias_suffix,
                attr_key("targetActivity"): main_target_name,
                attr_key("enabled"): "true" if default_enabled else "false",
                attr_key("exported"): "true",
                attr_key("icon"): f"@mipmap/ic_launcher_{variant}",
                attr_key("roundIcon"): f"@mipmap/ic_launcher_{variant}_round",
                attr_key("label"): label_attr,
            },
        )
        intent_filter = ET.SubElement(alias_el, "intent-filter")
        ET.SubElement(
            intent_filter,
            "action",
            {attr_key("name"): "android.intent.action.MAIN"},
        )
        ET.SubElement(
            intent_filter,
            "category",
            {attr_key("name"): "android.intent.category.LAUNCHER"},
        )
        ET.SubElement(
            intent_filter,
            "category",
            {attr_key("name"): "android.intent.category.LEANBACK_LAUNCHER"},
        )
        app.insert(insert_pos + offset, alias_el)

    ET.indent(tree, space="    ")
    xml_out = ET.tostring(root, encoding="unicode")
    manifest_path.write_text(f'<?xml version="1.0" encoding="utf-8"?>\n{xml_out}\n', encoding="utf-8")

def build_media_playback_service_kotlin(pkg_name: str) -> str:
    return f"""package {pkg_name}

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.Executors

class MediaPlaybackService : Service() {{
  private var wakeLock: PowerManager.WakeLock? = null
  private var wifiLock: WifiManager.WifiLock? = null
  private var mediaSession: MediaSession? = null
  private val mainHandler = Handler(Looper.getMainLooper())
  private val artworkExecutor = Executors.newSingleThreadExecutor()

  private var currentActive: Boolean = false
  private var currentPlaying: Boolean = false
  private var currentTitle: String = "XMedia"
  private var currentArtist: String = ""
  private var currentAlbum: String = ""
  private var currentDurationMs: Long = 0L
  private var currentPositionMs: Long = 0L
  private var currentPlaybackRate: Float = 1.0f
  private var currentArtworkUrl: String = ""
  private var cachedArtworkUrl: String = ""
  private var cachedArtworkBitmap: Bitmap? = null
  private var artworkLoadingUrl: String = ""
  private var artworkRetryCount: Int = 0

  private val detachForegroundRunnable = Runnable {{
    if (!currentActive || currentPlaying) return@Runnable
    releaseLocks()
    if (isForeground) {{
      try {{
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {{
          stopForeground(STOP_FOREGROUND_DETACH)
        }} else {{
          @Suppress("DEPRECATION")
          stopForeground(false)
        }}
      }} catch (_: Throwable) {{
        // Ignore detach errors.
      }}
      isForeground = false
    }}
    try {{
      val nm = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
      nm?.notify(NOTIFICATION_ID, buildNotification(false))
    }} catch (_: Throwable) {{
      // Ignore notification errors.
    }}
  }}

  override fun onCreate() {{
    super.onCreate()
    isRunning = true
    ensureNotificationChannel()
    initMediaSession()
  }}

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {{
    val action = intent?.action ?: ACTION_UPDATE
    when (action) {{
      ACTION_STOP -> {{
        stopPlaybackService()
        return START_NOT_STICKY
      }}
      ACTION_CMD_PREV -> {{
        promoteForPlaybackControl()
        MainActivity.dispatchMediaControl("prev", -1L)
        return START_NOT_STICKY
      }}
      ACTION_CMD_PLAY_PAUSE -> {{
        if (!currentPlaying) {{
          promoteForPlaybackControl()
        }}
        MainActivity.dispatchMediaControl(if (currentPlaying) "pause" else "play", -1L)
        return START_NOT_STICKY
      }}
      ACTION_CMD_NEXT -> {{
        promoteForPlaybackControl()
        MainActivity.dispatchMediaControl("next", -1L)
        return START_NOT_STICKY
      }}
    }}

    val active = intent?.getBooleanExtra(EXTRA_ACTIVE, false) ?: false
    val playing = active && (intent?.getBooleanExtra(EXTRA_PLAYING, false) ?: false)
    val expectForeground = intent?.getBooleanExtra(EXTRA_EXPECT_FOREGROUND, false) ?: false
    val title = intent?.getStringExtra(EXTRA_TITLE).orEmpty().ifBlank {{ "XMedia" }}
    val artist = intent?.getStringExtra(EXTRA_ARTIST).orEmpty()
    val album = intent?.getStringExtra(EXTRA_ALBUM).orEmpty()
    val durationMs = (intent?.getLongExtra(EXTRA_DURATION_MS, 0L) ?: 0L).coerceAtLeast(0L)
    val positionMs = (intent?.getLongExtra(EXTRA_POSITION_MS, 0L) ?: 0L).coerceAtLeast(0L)
    val rawRate = intent?.getFloatExtra(EXTRA_PLAYBACK_RATE, 1.0f) ?: 1.0f
    val playbackRate = if (rawRate.isFinite() && rawRate > 0f) rawRate else 1.0f
    val artworkUrl = intent?.getStringExtra(EXTRA_ARTWORK_URL).orEmpty().trim()

    if (!active) {{
      stopPlaybackService()
      return START_NOT_STICKY
    }}

    currentActive = true
    currentPlaying = playing
    currentTitle = title
    currentArtist = artist
    currentAlbum = album
    currentDurationMs = durationMs
    currentPositionMs = positionMs
    currentPlaybackRate = playbackRate

    if (artworkUrl != currentArtworkUrl) {{
      currentArtworkUrl = artworkUrl
      artworkLoadingUrl = ""
      artworkRetryCount = 0
      if (artworkUrl.isEmpty()) {{
        cachedArtworkUrl = ""
        cachedArtworkBitmap = null
      }} else if (artworkUrl != cachedArtworkUrl || cachedArtworkBitmap == null) {{
        cachedArtworkBitmap = null
        loadArtworkAsync(artworkUrl)
      }}
    }} else if (
      artworkUrl.isNotEmpty() &&
      cachedArtworkBitmap == null &&
      artworkLoadingUrl != artworkUrl &&
      artworkRetryCount < 2
    ) {{
      loadArtworkAsync(artworkUrl)
    }}

    if (playing) {{
      mainHandler.removeCallbacks(detachForegroundRunnable)
      acquireLocks()
    }}

    updateMediaSession()
    publishNotification(playing, expectForeground)
    return START_NOT_STICKY
  }}

  override fun onDestroy() {{
    mainHandler.removeCallbacks(detachForegroundRunnable)
    isRunning = false
    isForeground = false
    releaseLocks()
    artworkExecutor.shutdownNow()
    try {{
      mediaSession?.isActive = false
      mediaSession?.release()
    }} catch (_: Throwable) {{
      // Ignore release errors.
    }}
    mediaSession = null
    super.onDestroy()
  }}

  private fun stopPlaybackService() {{
    mainHandler.removeCallbacks(detachForegroundRunnable)
    currentActive = false
    currentPlaying = false
    updateMediaSession()
    releaseLocks()
    try {{
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {{
        stopForeground(STOP_FOREGROUND_REMOVE)
      }} else {{
        @Suppress("DEPRECATION")
        stopForeground(true)
      }}
    }} catch (_: Throwable) {{
      // Ignore non-fatal foreground stop errors.
    }}
    isForeground = false
    stopSelf()
  }}

  private fun promoteForPlaybackControl() {{
    if (!currentActive) return
    mainHandler.removeCallbacks(detachForegroundRunnable)
    acquireLocks()
    if (!isForeground) {{
      promoteToForeground(buildNotification(true), forceStartForeground = true)
    }}
  }}

  private fun ensureNotificationChannel() {{
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
    val nm = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
    if (nm.getNotificationChannel(CHANNEL_ID) != null) return
    val channel = NotificationChannel(
      CHANNEL_ID,
      "Media Playback",
      NotificationManager.IMPORTANCE_LOW,
    ).apply {{
      description = "Media playback controls and progress"
      setShowBadge(false)
      lockscreenVisibility = Notification.VISIBILITY_PUBLIC
    }}
    nm.createNotificationChannel(channel)
  }}

  private fun initMediaSession() {{
    try {{
      val session = MediaSession(this, "XMediaPlayback")
      session.setCallback(object : MediaSession.Callback() {{
        override fun onPlay() {{
          promoteForPlaybackControl()
          MainActivity.dispatchMediaControl("play", -1L)
        }}

        override fun onPause() {{
          MainActivity.dispatchMediaControl("pause", -1L)
        }}

        override fun onSkipToPrevious() {{
          promoteForPlaybackControl()
          MainActivity.dispatchMediaControl("prev", -1L)
        }}

        override fun onSkipToNext() {{
          promoteForPlaybackControl()
          MainActivity.dispatchMediaControl("next", -1L)
        }}

        override fun onSeekTo(pos: Long) {{
          val clamped = pos.coerceAtLeast(0L)
          currentPositionMs = clamped
          updateMediaSession()
          MainActivity.dispatchMediaControl("seek", clamped)
        }}

        override fun onStop() {{
          MainActivity.dispatchMediaControl("pause", -1L)
        }}
      }})
      session.isActive = true
      mediaSession = session
    }} catch (_: Throwable) {{
      mediaSession = null
    }}
  }}

  private fun loadArtworkAsync(url: String) {{
    artworkLoadingUrl = url
    val authHeader = loopbackArtworkAuthHeader
    artworkExecutor.execute {{
      val bmp = fetchBitmap(url, authHeader)
      mainHandler.post {{
        if (artworkLoadingUrl == url) {{
          artworkLoadingUrl = ""
        }}
        if (!currentActive || currentArtworkUrl != url) return@post
        if (bmp != null) {{
          cachedArtworkUrl = url
          cachedArtworkBitmap = bmp
          artworkRetryCount = 0
          updateMediaSession()
          publishNotification(currentPlaying, forceStartForeground = false)
        }} else {{
          artworkRetryCount += 1
        }}
      }}
    }}
  }}

  private fun fetchBitmap(rawUrl: String, authHeader: String): Bitmap? {{
    if (!rawUrl.startsWith("http://") && !rawUrl.startsWith("https://")) return null
    var conn: HttpURLConnection? = null
    return try {{
      val parsed = URL(rawUrl)
      val host = parsed.host.lowercase()
      val isLoopbackHttp = parsed.protocol.equals("http", ignoreCase = true) &&
        (host == "127.0.0.1" || host == "localhost" || host == "::1" || host == "[::1]")
      conn = (parsed.openConnection() as? HttpURLConnection) ?: return null
      conn.connectTimeout = 5000
      conn.readTimeout = 10000
      if (isLoopbackHttp && authHeader.isNotEmpty()) {{
        conn.setRequestProperty("Authorization", authHeader)
        conn.instanceFollowRedirects = false
      }} else {{
        conn.instanceFollowRedirects = true
      }}
      if (conn.responseCode !in 200..299) return null
      conn.inputStream.use {{ stream ->
        val raw = BitmapFactory.decodeStream(stream) ?: return null
        val maxSide = 512
        if (raw.width > maxSide || raw.height > maxSide) {{
          val scale = maxSide.toFloat() / maxOf(raw.width, raw.height).toFloat()
          val scaled = Bitmap.createScaledBitmap(
            raw,
            (raw.width * scale).toInt().coerceAtLeast(1),
            (raw.height * scale).toInt().coerceAtLeast(1),
            true,
          )
          if (scaled != raw) raw.recycle()
          scaled
        }} else {{
          raw
        }}
      }}
    }} catch (_: Throwable) {{
      null
    }} finally {{
      try {{
        conn?.disconnect()
      }} catch (_: Throwable) {{
        // Ignore disconnect errors.
      }}
    }}
  }}

  private fun updateMediaSession() {{
    val session = mediaSession ?: return
    try {{
      if (currentActive) {{
        val metaBuilder = MediaMetadata.Builder()
          .putString(MediaMetadata.METADATA_KEY_TITLE, currentTitle)
          .putString(MediaMetadata.METADATA_KEY_ARTIST, currentArtist)
          .putString(MediaMetadata.METADATA_KEY_ALBUM, currentAlbum)
        if (currentDurationMs > 0L) {{
          metaBuilder.putLong(MediaMetadata.METADATA_KEY_DURATION, currentDurationMs)
        }}
        val art = cachedArtworkBitmap
        if (art != null && !art.isRecycled) {{
          metaBuilder.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, art)
          metaBuilder.putBitmap(MediaMetadata.METADATA_KEY_ART, art)
        }}
        session.setMetadata(metaBuilder.build())
      }}

      val pbState = when {{
        !currentActive -> PlaybackState.STATE_STOPPED
        currentPlaying -> PlaybackState.STATE_PLAYING
        else -> PlaybackState.STATE_PAUSED
      }}
      val actions = PlaybackState.ACTION_PLAY or
        PlaybackState.ACTION_PAUSE or
        PlaybackState.ACTION_PLAY_PAUSE or
        PlaybackState.ACTION_SKIP_TO_PREVIOUS or
        PlaybackState.ACTION_SKIP_TO_NEXT or
        PlaybackState.ACTION_SEEK_TO or
        PlaybackState.ACTION_STOP
      val state = PlaybackState.Builder()
        .setState(
          pbState,
          currentPositionMs.coerceAtLeast(0L),
          if (currentPlaying) currentPlaybackRate else 0.0f,
          SystemClock.elapsedRealtime(),
        )
        .setActions(actions)
        .build()
      session.setPlaybackState(state)
      session.isActive = currentActive
    }} catch (_: Throwable) {{
      // Ignore MediaSession errors.
    }}
  }}

  private fun promoteToForeground(notification: Notification, forceStartForeground: Boolean) {{
    if (isForeground && !forceStartForeground) {{
      try {{
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
        nm?.notify(NOTIFICATION_ID, notification)
      }} catch (_: Throwable) {{
        // Ignore notification errors.
      }}
      return
    }}
    try {{
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {{
        startForeground(
          NOTIFICATION_ID,
          notification,
          ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK,
        )
      }} else {{
        startForeground(NOTIFICATION_ID, notification)
      }}
      isForeground = true
    }} catch (_: Throwable) {{
      // Fallback to posting notification directly if foreground promotion is restricted.
      try {{
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
        nm?.notify(NOTIFICATION_ID, notification)
      }} catch (_: Throwable) {{
        // Ignore notification errors.
      }}
    }}
  }}

  private fun publishNotification(playing: Boolean, forceStartForeground: Boolean = false) {{
    val notification = buildNotification(playing)
    if (playing) {{
      mainHandler.removeCallbacks(detachForegroundRunnable)
      promoteToForeground(notification, forceStartForeground)
    }} else {{
      try {{
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
        nm?.notify(NOTIFICATION_ID, notification)
      }} catch (_: Throwable) {{
        // Ignore notification errors.
      }}
      if (isForeground) {{
        mainHandler.removeCallbacks(detachForegroundRunnable)
        mainHandler.postDelayed(detachForegroundRunnable, DETACH_FOREGROUND_DELAY_MS)
      }} else {{
        releaseLocks()
      }}
    }}
  }}

  private fun serviceActionPendingIntent(action: String, requestCode: Int): PendingIntent {{
    val intent = Intent(this, MediaPlaybackService::class.java).apply {{
      this.action = action
    }}
    val flags = PendingIntent.FLAG_UPDATE_CURRENT or
      (if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) PendingIntent.FLAG_IMMUTABLE else 0)
    return PendingIntent.getService(this, requestCode, intent, flags)
  }}

  private fun buildNotification(playing: Boolean): Notification {{
    val launchIntent = Intent(this, MainActivity::class.java).apply {{
      flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
    }}
    val pendingFlags = PendingIntent.FLAG_UPDATE_CURRENT or
      (if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) PendingIntent.FLAG_IMMUTABLE else 0)
    val contentIntent = PendingIntent.getActivity(this, 0, launchIntent, pendingFlags)

    val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {{
      Notification.Builder(this, CHANNEL_ID)
    }} else {{
      @Suppress("DEPRECATION")
      Notification.Builder(this)
    }}

    val smallIconRes = resources.getIdentifier("ic_stat_xmedia_music", "drawable", packageName)
      .takeIf {{ it != 0 }}
      ?: android.R.drawable.ic_media_play

    val prevAction = Notification.Action.Builder(
      android.R.drawable.ic_media_previous,
      "Previous",
      serviceActionPendingIntent(ACTION_CMD_PREV, 101),
    ).build()
    val playPauseAction = Notification.Action.Builder(
      if (playing) android.R.drawable.ic_media_pause else android.R.drawable.ic_media_play,
      if (playing) "Pause" else "Play",
      serviceActionPendingIntent(ACTION_CMD_PLAY_PAUSE, 102),
    ).build()
    val nextAction = Notification.Action.Builder(
      android.R.drawable.ic_media_next,
      "Next",
      serviceActionPendingIntent(ACTION_CMD_NEXT, 103),
    ).build()

    builder
      .setSmallIcon(smallIconRes)
      .setContentTitle(currentTitle)
      .setContentText(currentArtist.ifBlank {{ currentAlbum.ifBlank {{ "XMedia" }} }})
      .setSubText(currentAlbum.takeIf {{ it.isNotBlank() && it != currentArtist }})
      .setContentIntent(contentIntent)
      .setVisibility(Notification.VISIBILITY_PUBLIC)
      .setOngoing(playing)
      .setOnlyAlertOnce(true)
      .addAction(prevAction)
      .addAction(playPauseAction)
      .addAction(nextAction)

    val art = cachedArtworkBitmap
    if (art != null && !art.isRecycled) {{
      builder.setLargeIcon(art)
    }}

    val token = mediaSession?.sessionToken
    if (token != null) {{
      builder.style = Notification.MediaStyle()
        .setMediaSession(token)
        .setShowActionsInCompactView(0, 1, 2)
    }}
    return builder.build()
  }}

  private fun acquireLocks() {{
    try {{
      val pm = getSystemService(Context.POWER_SERVICE) as? PowerManager
      if (pm != null) {{
        val wl = wakeLock ?: pm.newWakeLock(
          PowerManager.PARTIAL_WAKE_LOCK,
          "$packageName:MediaPlaybackWakeLock",
        ).apply {{
          setReferenceCounted(false)
          wakeLock = this
        }}
        if (!wl.isHeld) {{
          wl.acquire(WAKE_LOCK_TIMEOUT_MS)
        }}
      }}
    }} catch (_: Throwable) {{
      // Ignore WakeLock errors on restricted devices.
    }}
    try {{
      val wm = applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
      if (wm != null) {{
        val lockMode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {{
          WifiManager.WIFI_MODE_FULL_LOW_LATENCY
        }} else {{
          @Suppress("DEPRECATION")
          WifiManager.WIFI_MODE_FULL_HIGH_PERF
        }}
        val fl = wifiLock ?: wm.createWifiLock(
          lockMode,
          "$packageName:MediaPlaybackWifiLock",
        ).apply {{
          setReferenceCounted(false)
          wifiLock = this
        }}
        if (!fl.isHeld) {{
          fl.acquire()
        }}
      }}
    }} catch (_: Throwable) {{
      // Ignore WifiLock errors.
    }}
  }}

  private fun releaseLocks() {{
    try {{
      if (wakeLock?.isHeld == true) wakeLock?.release()
    }} catch (_: Throwable) {{
      // Ignore release errors.
    }}
    try {{
      if (wifiLock?.isHeld == true) wifiLock?.release()
    }} catch (_: Throwable) {{
      // Ignore release errors.
    }}
  }}

  companion object {{
    @Volatile var isRunning: Boolean = false
    @Volatile var isForeground: Boolean = false
    @Volatile private var loopbackArtworkAuthHeader: String = ""

    fun updateArtworkAuthHeader(authHeader: String) {{
      loopbackArtworkAuthHeader = authHeader.trim()
    }}

    const val ACTION_UPDATE = "app.xmedia.client.action.MEDIA_UPDATE"
    const val ACTION_STOP = "app.xmedia.client.action.MEDIA_STOP"
    const val ACTION_CMD_PREV = "app.xmedia.client.action.MEDIA_CMD_PREV"
    const val ACTION_CMD_PLAY_PAUSE = "app.xmedia.client.action.MEDIA_CMD_PLAY_PAUSE"
    const val ACTION_CMD_NEXT = "app.xmedia.client.action.MEDIA_CMD_NEXT"
    const val EXTRA_ACTIVE = "active"
    const val EXTRA_PLAYING = "playing"
    const val EXTRA_EXPECT_FOREGROUND = "expect_foreground"
    const val EXTRA_TITLE = "title"
    const val EXTRA_ARTIST = "artist"
    const val EXTRA_ALBUM = "album"
    const val EXTRA_DURATION_MS = "duration_ms"
    const val EXTRA_POSITION_MS = "position_ms"
    const val EXTRA_PLAYBACK_RATE = "playback_rate"
    const val EXTRA_ARTWORK_URL = "artwork_url"
    private const val CHANNEL_ID = "xmedia_media_playback"
    private const val NOTIFICATION_ID = 0x584D01
    private const val DETACH_FOREGROUND_DELAY_MS = 5_000L
    private const val WAKE_LOCK_TIMEOUT_MS = 6L * 60L * 60L * 1000L
  }}
}}
"""


def build_main_activity_kotlin(pkg_name: str, has_edge_to_edge: bool) -> str:
    edge_import = "\nimport androidx.activity.enableEdgeToEdge" if has_edge_to_edge else ""
    edge_call = "\n    enableEdgeToEdge()" if has_edge_to_edge else ""
    safe_name_regex = r'Regex("[/\\\\:*?\"<>|\\p{Cntrl}]")'
    return f"""package {pkg_name}

import android.Manifest
import android.app.Activity
import android.app.ActivityManager
import android.content.ComponentName
import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import android.graphics.Color
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.provider.Settings
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.webkit.MimeTypeMap
import android.webkit.WebView{edge_import}
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.lang.ref.WeakReference
import java.util.Locale
import java.util.UUID
import java.util.concurrent.Executors

class MainActivity : TauriActivity() {{
  @Volatile private var pendingIconVariant: String? = null
  @Volatile private var mediaPlaybackActive: Boolean = false
  @Volatile private var mediaSessionAlive: Boolean = false
  @Volatile private var notificationPermissionRequested: Boolean = false
  @Volatile private var videoFullscreenActive: Boolean = false
  @Volatile private var directoryPickPending: Boolean = false
  @Volatile private var lastDirectoryPickResultJson: String? = null
  private var mpvSurfaceView: SurfaceView? = null
  private val mainHandler = Handler(Looper.getMainLooper())
  private val ioExecutor = Executors.newSingleThreadExecutor()
  private val incomingFilesLock = Any()
  private val pendingIncomingFiles = mutableListOf<IncomingFileRecord>()
  private val unlockOrientationRunnable = Runnable {{
    if (!videoFullscreenActive && !isFinishing && !isDestroyed) {{
      try {{
        requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
      }} catch (_: Throwable) {{
        // Ignore orientation unlock errors.
      }}
    }}
  }}

  private external fun nativeOnMpvSurfaceCreated(surface: Surface)
  private external fun nativeOnMpvSurfaceChanged(width: Int, height: Int)
  private external fun nativeOnMpvSurfaceDestroyed()

  override fun onCreate(savedInstanceState: Bundle?) {{{edge_call}
    super.onCreate(savedInstanceState)
    activeRef = WeakReference(this)
    installWindowInsetsBridge()
    handleIncomingIntent(intent)
  }}

  override fun onNewIntent(intent: Intent) {{
    super.onNewIntent(intent)
    setIntent(intent)
    handleIncomingIntent(intent)
  }}

  override fun onWebViewCreate(webView: WebView) {{
    super.onWebViewCreate(webView)
    findViewById<View>(android.R.id.content)?.let {{ ViewCompat.requestApplyInsets(it) }}
  }}

  override fun onResume() {{
    super.onResume()
    activeRef = WeakReference(this)
    notifyWebViewEvent("__xmediaPermissionsChanged")
  }}

  override fun onRequestPermissionsResult(
    requestCode: Int,
    permissions: Array<out String>,
    grantResults: IntArray,
  ) {{
    super.onRequestPermissionsResult(requestCode, permissions, grantResults)
    if (requestCode == REQ_POST_NOTIFICATIONS || requestCode == REQ_STORAGE_PERMISSION) {{
      notifyWebViewEvent("__xmediaPermissionsChanged")
    }}
  }}

  @Suppress("DEPRECATION")
  override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {{
    super.onActivityResult(requestCode, resultCode, data)
    if (requestCode == REQ_PICK_STORAGE_DIR) {{
      val result = JSONObject()
      if (resultCode != Activity.RESULT_OK || data?.data == null) {{
        result.put("status", "cancelled")
      }} else {{
        val treeUri = data.data!!
        try {{
          val flags = data.flags and (Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
          if (flags != 0) {{
            contentResolver.takePersistableUriPermission(treeUri, flags)
          }}
        }} catch (_: Throwable) {{
          // Persistable permission is best-effort when using direct filesystem paths.
        }}
        val resolvedPath = resolveTreeUriToFilesystemPath(treeUri)
        if (resolvedPath != null) {{
          result.put("status", "selected")
          result.put("path", resolvedPath)
        }} else {{
          result.put("status", "error")
          result.put("error", "Selected folder is not on local storage; please pick a folder in internal storage or SD card")
        }}
      }}
      lastDirectoryPickResultJson = result.toString()
      directoryPickPending = false
      notifyWebViewEvent("__xmediaDirectoryPicked")
    }}
  }}

  private fun defaultVisibleStorageDir(): String {{
    return try {{
      val extRoot = Environment.getExternalStorageDirectory()
      File(extRoot, "XMedia").absolutePath
    }} catch (_: Throwable) {{
      "/storage/emulated/0/XMedia"
    }}
  }}

  private fun isStoragePermissionGranted(): Pair<Boolean, Boolean> {{
    return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {{
      val manageAll = Environment.isExternalStorageManager()
      Pair(manageAll, manageAll)
    }} else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {{
      val readOk = checkSelfPermission(Manifest.permission.READ_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED
      val writeOk = checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED
      Pair(readOk && writeOk, readOk && writeOk)
    }} else {{
      Pair(true, true)
    }}
  }}

  private fun isNotificationPermissionGranted(): Boolean {{
    return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {{
      checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED
    }} else {{
      true
    }}
  }}

  fun getPermissionsStatusJson(): String {{
    val (storageGranted, manageAll) = isStoragePermissionGranted()
    val notifGranted = isNotificationPermissionGranted()
    val obj = JSONObject()
    obj.put("platform", "android")
    obj.put("sdk_int", Build.VERSION.SDK_INT)
    obj.put("storage_granted", storageGranted)
    obj.put("storage_manage_all", manageAll)
    obj.put("notifications_granted", notifGranted)
    obj.put("notifications_required", Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU)
    obj.put("default_storage_dir", defaultVisibleStorageDir())
    return obj.toString()
  }}

  fun requestStoragePermission() {{
    runOnUiThread {{
      if (isDestroyed || isFinishing) return@runOnUiThread
      try {{
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {{
          val perAppIntent = Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION).apply {{
            data = Uri.parse("package:$packageName")
          }}
          try {{
            startActivity(perAppIntent)
          }} catch (_: Throwable) {{
            startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION))
          }}
        }} else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {{
          requestPermissions(
            arrayOf(
              Manifest.permission.READ_EXTERNAL_STORAGE,
              Manifest.permission.WRITE_EXTERNAL_STORAGE,
            ),
            REQ_STORAGE_PERMISSION,
          )
        }}
      }} catch (_: Throwable) {{
        // Ignore OEM settings launch restrictions.
      }}
    }}
  }}

  fun requestNotificationPermission() {{
    runOnUiThread {{
      if (isDestroyed || isFinishing) return@runOnUiThread
      if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {{
        notifyWebViewEvent("__xmediaPermissionsChanged")
        return@runOnUiThread
      }}
      try {{
        if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) {{
          notifyWebViewEvent("__xmediaPermissionsChanged")
          return@runOnUiThread
        }}
        if (notificationPermissionRequested && !shouldShowRequestPermissionRationale(Manifest.permission.POST_NOTIFICATIONS)) {{
          val intent = Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).apply {{
            putExtra(Settings.EXTRA_APP_PACKAGE, packageName)
          }}
          startActivity(intent)
        }} else {{
          notificationPermissionRequested = true
          requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), REQ_POST_NOTIFICATIONS)
        }}
      }} catch (_: Throwable) {{
        // Ignore permission request errors.
      }}
    }}
  }}

  @Suppress("DEPRECATION")
  fun launchDirectoryPicker() {{
    runOnUiThread {{
      if (isDestroyed || isFinishing) return@runOnUiThread
      lastDirectoryPickResultJson = null
      directoryPickPending = true
      try {{
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).apply {{
          addFlags(
            Intent.FLAG_GRANT_READ_URI_PERMISSION
              or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
              or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION
              or Intent.FLAG_GRANT_PREFIX_URI_PERMISSION
          )
          if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {{
            val initialUri = DocumentsContract.buildDocumentUri(
              "com.android.externalstorage.documents",
              "primary:",
            )
            putExtra(DocumentsContract.EXTRA_INITIAL_URI, initialUri)
          }}
        }}
        startActivityForResult(intent, REQ_PICK_STORAGE_DIR)
      }} catch (err: Throwable) {{
        val obj = JSONObject()
        obj.put("status", "error")
        obj.put("error", err.message ?: "Failed to open system folder picker")
        lastDirectoryPickResultJson = obj.toString()
        directoryPickPending = false
        notifyWebViewEvent("__xmediaDirectoryPicked")
      }}
    }}
  }}

  fun pollDirectoryPickerResultJson(): String {{
    if (directoryPickPending) return JSONObject().put("status", "pending").toString()
    val res = lastDirectoryPickResultJson ?: return JSONObject().put("status", "idle").toString()
    lastDirectoryPickResultJson = null
    return res
  }}

  fun getPendingIncomingFilesJson(): String {{
    val arr = JSONArray()
    synchronized(incomingFilesLock) {{
      for (item in pendingIncomingFiles) {{
        val obj = JSONObject()
        obj.put("id", item.id)
        obj.put("filename", item.filename)
        obj.put("temp_path", item.tempPath)
        obj.put("mime_type", item.mimeType)
        obj.put("size_bytes", item.sizeBytes)
        obj.put("action", item.action)
        arr.put(obj)
      }}
    }}
    return arr.toString()
  }}

  fun removePendingIncomingFile(id: String) {{
    synchronized(incomingFilesLock) {{
      pendingIncomingFiles.removeAll {{ it.id == id }}
    }}
  }}

  fun scanMediaFile(path: String) {{
    val clean = path.trim()
    if (clean.isEmpty()) return
    try {{
      MediaScannerConnection.scanFile(applicationContext, arrayOf(clean), null, null)
    }} catch (_: Throwable) {{
      // Best-effort MediaStore refresh.
    }}
  }}

  private fun resolveTreeUriToFilesystemPath(treeUri: Uri): String? {{
    return try {{
      if (treeUri.authority != "com.android.externalstorage.documents") {{
        return null
      }}
      val docId = DocumentsContract.getTreeDocumentId(treeUri) ?: return null
      val parts = docId.split(":", limit = 2)
      val volume = parts.getOrNull(0)?.trim().orEmpty()
      val rel = parts.getOrNull(1)?.trim('/')?.trim().orEmpty()
      val basePath = if (volume.equals("primary", ignoreCase = true) || volume.isEmpty()) {{
        Environment.getExternalStorageDirectory().absolutePath
      }} else {{
        "/storage/$volume"
      }}
      if (rel.isEmpty()) basePath else "$basePath/$rel"
    }} catch (_: Throwable) {{
      null
    }}
  }}

  private fun handleIncomingIntent(incoming: Intent?) {{
    if (incoming == null) return
    val action = incoming.action ?: return
    val kind: String
    val uris = LinkedHashSet<Uri>()
    when (action) {{
      Intent.ACTION_VIEW -> {{
        kind = "view"
        incoming.data?.let {{ uris.add(it) }}
        incoming.clipData?.let {{ clip ->
          for (i in 0 until clip.itemCount) {{
            clip.getItemAt(i)?.uri?.let {{ uris.add(it) }}
          }}
        }}
      }}
      Intent.ACTION_SEND -> {{
        kind = "send"
        val streamUri: Uri? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {{
          incoming.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
        }} else {{
          @Suppress("DEPRECATION")
          incoming.getParcelableExtra(Intent.EXTRA_STREAM)
        }}
        streamUri?.let {{ uris.add(it) }}
        incoming.clipData?.let {{ clip ->
          for (i in 0 until clip.itemCount) {{
            clip.getItemAt(i)?.uri?.let {{ uris.add(it) }}
          }}
        }}
      }}
      Intent.ACTION_SEND_MULTIPLE -> {{
        kind = "send"
        val streamList: List<Uri>? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {{
          incoming.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java)
        }} else {{
          @Suppress("DEPRECATION")
          incoming.getParcelableArrayListExtra(Intent.EXTRA_STREAM)
        }}
        streamList?.forEach {{ uris.add(it) }}
        incoming.clipData?.let {{ clip ->
          for (i in 0 until clip.itemCount) {{
            clip.getItemAt(i)?.uri?.let {{ uris.add(it) }}
          }}
        }}
      }}
      else -> return
    }}

    if (uris.isEmpty()) return
    val intentMime = incoming.type?.trim().orEmpty()
    val uriSnapshot = uris.toList()
    ioExecutor.execute {{
      val stageDir = File(cacheDir, "incoming_intents")
      stageDir.mkdirs()
      var addedAny = false
      for (uri in uriSnapshot) {{
        try {{
          val mime = contentResolver.getType(uri)?.trim()?.takeIf {{ it.isNotEmpty() }} ?: intentMime
          val displayName = resolveDisplayNameForUri(uri, mime)
          val id = UUID.randomUUID().toString()
          val safeName = displayName.replace({safe_name_regex}, "_").ifBlank {{ "file" }}
          val destFile = File(stageDir, "${{id}}_${{safeName}}")
          var totalBytes = 0L
          val inputStream = try {{
            contentResolver.openInputStream(uri)
          }} catch (_: Throwable) {{
            if (uri.scheme == "file" && !uri.path.isNullOrBlank()) {{
              File(uri.path!!).takeIf {{ it.isFile && it.canRead() }}?.inputStream()
            }} else {{
              null
            }}
          }}
          inputStream?.use {{ input ->
            FileOutputStream(destFile).use {{ output ->
              val buf = ByteArray(64 * 1024)
              while (true) {{
                val read = input.read(buf)
                if (read <= 0) break
                output.write(buf, 0, read)
                totalBytes += read
              }}
              output.flush()
            }}
          }} ?: continue
          if (totalBytes <= 0L) {{
            destFile.delete()
            continue
          }}
          synchronized(incomingFilesLock) {{
            pendingIncomingFiles.add(
              IncomingFileRecord(
                id = id,
                filename = displayName,
                tempPath = destFile.absolutePath,
                mimeType = mime,
                sizeBytes = totalBytes,
                action = kind,
              )
            )
          }}
          addedAny = true
        }} catch (_: Throwable) {{
          // Skip unreadable URIs without crashing the activity.
        }}
      }}
      if (addedAny) {{
        notifyWebViewEvent("__xmediaIncomingFiles")
      }}
    }}
  }}

  private fun resolveDisplayNameForUri(uri: Uri, mimeType: String): String {{
    var name: String? = null
    if (uri.scheme == "content") {{
      try {{
        contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {{ cursor ->
          if (cursor.moveToFirst()) {{
            val idx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
            if (idx >= 0) {{
              name = cursor.getString(idx)?.trim()
            }}
          }}
        }}
      }} catch (_: Throwable) {{
        // Fallback to path segment below.
      }}
    }}
    if (name.isNullOrBlank()) {{
      name = uri.lastPathSegment?.substringAfterLast('/')?.trim()
    }}
    var resolved = name?.takeIf {{ it.isNotBlank() }} ?: "imported_file"
    if (!resolved.contains('.') && mimeType.isNotBlank() && mimeType != "*/*" && mimeType != "application/octet-stream") {{
      val ext = MimeTypeMap.getSingleton().getExtensionFromMimeType(mimeType)
      if (!ext.isNullOrBlank()) {{
        resolved = "$resolved.$ext"
      }}
    }}
    return resolved
  }}

  private fun notifyWebViewEvent(fnName: String) {{
    runOnUiThread {{
      if (isDestroyed || isFinishing) return@runOnUiThread
      val wv = findWebView(window.decorView) ?: return@runOnUiThread
      try {{
        wv.evaluateJavascript("window.$fnName && window.$fnName();", null)
      }} catch (_: Throwable) {{
        // Ignore JS dispatch errors before WebView page finishes booting.
      }}
    }}
  }}

  private fun statusBarFallbackPx(): Int {{
    val resId = resources.getIdentifier("status_bar_height", "dimen", "android")
    return if (resId > 0) resources.getDimensionPixelSize(resId).coerceAtLeast(0) else 0
  }}

  private fun installWindowInsetsBridge() {{
    val contentView = findViewById<View>(android.R.id.content) ?: return
    ViewCompat.setOnApplyWindowInsetsListener(contentView) {{ view, insets ->
      val ime = insets.getInsets(WindowInsetsCompat.Type.ime())
      val imeVisible = insets.isVisible(WindowInsetsCompat.Type.ime()) && ime.bottom > 0
      val bottomPad = if (imeVisible) ime.bottom else 0
      if (view.paddingBottom != bottomPad) {{
        view.setPadding(view.paddingLeft, view.paddingTop, view.paddingRight, bottomPad)
      }}

      val sysBars = insets.getInsets(
        WindowInsetsCompat.Type.statusBars()
          or WindowInsetsCompat.Type.displayCutout()
          or WindowInsetsCompat.Type.navigationBars()
      )
      val topPx = if (!videoFullscreenActive && sysBars.top <= 0) {{
        statusBarFallbackPx()
      }} else {{
        sysBars.top
      }}
      val bottomSafePx = if (imeVisible) 0 else sysBars.bottom
      applyHostSafeAreaInsets(topPx, sysBars.right, bottomSafePx, sysBars.left)
      insets
    }}
    ViewCompat.requestApplyInsets(contentView)
  }}

  private fun applyHostSafeAreaInsets(topPx: Int, rightPx: Int, bottomPx: Int, leftPx: Int) {{
    val wv = findWebView(window.decorView) ?: return
    val density = resources.displayMetrics.density.takeIf {{ it.isFinite() && it > 0f }} ?: 1f
    val topCss = topPx.coerceAtLeast(0).toFloat() / density
    val rightCss = rightPx.coerceAtLeast(0).toFloat() / density
    val bottomCss = bottomPx.coerceAtLeast(0).toFloat() / density
    val leftCss = leftPx.coerceAtLeast(0).toFloat() / density
    val js = String.format(
      Locale.US,
      "(function(){{var d=document.documentElement;if(!d||!d.style)return;" +
        "d.style.setProperty('--host-safe-area-top','%.2fpx');" +
        "d.style.setProperty('--host-safe-area-right','%.2fpx');" +
        "d.style.setProperty('--host-safe-area-bottom','%.2fpx');" +
        "d.style.setProperty('--host-safe-area-left','%.2fpx');}})();",
      topCss,
      rightCss,
      bottomCss,
      leftCss,
    )
    try {{
      wv.evaluateJavascript(js, null)
    }} catch (_: Throwable) {{
      // Ignore WebView JS injection errors during teardown.
    }}
  }}

  fun ensureMpvVideoSurface() {{
    runOnUiThread {{
      if (isDestroyed || isFinishing || mpvSurfaceView != null) return@runOnUiThread
      val webView = findWebView(window.decorView) ?: return@runOnUiThread
      val parent = webView.parent as? ViewGroup ?: return@runOnUiThread

      val surfaceView = SurfaceView(this).apply {{
        layoutParams = ViewGroup.LayoutParams(
          ViewGroup.LayoutParams.MATCH_PARENT,
          ViewGroup.LayoutParams.MATCH_PARENT,
        )
        visibility = View.GONE
        setZOrderOnTop(false)
        setZOrderMediaOverlay(false)
      }}

      surfaceView.holder.addCallback(object : SurfaceHolder.Callback {{
        override fun surfaceCreated(holder: SurfaceHolder) {{
          try {{
            nativeOnMpvSurfaceCreated(holder.surface)
          }} catch (_: UnsatisfiedLinkError) {{
            // Ignore when native library does not expose mpv surface hooks.
          }}
        }}

        override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {{
          try {{
            nativeOnMpvSurfaceChanged(width, height)
          }} catch (_: UnsatisfiedLinkError) {{
            // Ignore when native library does not expose mpv surface hooks.
          }}
        }}

        override fun surfaceDestroyed(holder: SurfaceHolder) {{
          try {{
            nativeOnMpvSurfaceDestroyed()
          }} catch (_: UnsatisfiedLinkError) {{
            // Ignore when native library does not expose mpv surface hooks.
          }}
        }}
      }})

      parent.addView(surfaceView, 0)
      mpvSurfaceView = surfaceView
    }}
  }}

  fun setMpvVideoSurfaceVisible(visible: Boolean) {{
    runOnUiThread {{
      if (isDestroyed || isFinishing) return@runOnUiThread
      if (visible && mpvSurfaceView == null) {{
        ensureMpvVideoSurface()
      }}
      val surfaceView = mpvSurfaceView
      val webView = findWebView(window.decorView)
      if (visible) {{
        webView?.setBackgroundColor(Color.TRANSPARENT)
        surfaceView?.visibility = View.VISIBLE
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
      }} else {{
        surfaceView?.visibility = View.GONE
        if (!videoFullscreenActive) {{
          window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        }}
      }}
    }}
  }}

  fun setVideoFullscreen(fullscreen: Boolean, orientation: String) {{
    val mode = orientation.trim().lowercase()
    runOnUiThread {{
      if (isDestroyed || isFinishing) return@runOnUiThread
      mainHandler.removeCallbacks(unlockOrientationRunnable)
      videoFullscreenActive = fullscreen
      try {{
        if (fullscreen) {{
          requestedOrientation = when (mode) {{
            "landscape" -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
            "portrait" -> ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
            else -> ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
          }}
          window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
          if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {{
            window.insetsController?.let {{ ctrl ->
              ctrl.systemBarsBehavior =
                WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
              ctrl.hide(WindowInsets.Type.statusBars() or WindowInsets.Type.navigationBars())
            }}
          }} else {{
            @Suppress("DEPRECATION")
            window.decorView.systemUiVisibility = (
              View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                or View.SYSTEM_UI_FLAG_FULLSCREEN
                or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                or View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                or View.SYSTEM_UI_FLAG_LAYOUT_STABLE
              )
          }}
        }} else {{
          if (mpvSurfaceView?.visibility != View.VISIBLE) {{
            window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
          }}
          if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {{
            window.insetsController?.show(
              WindowInsets.Type.statusBars() or WindowInsets.Type.navigationBars()
            )
          }} else {{
            @Suppress("DEPRECATION")
            window.decorView.systemUiVisibility = View.SYSTEM_UI_FLAG_VISIBLE
          }}
          requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
          mainHandler.postDelayed(unlockOrientationRunnable, 900L)
        }}
        findViewById<View>(android.R.id.content)?.let {{ ViewCompat.requestApplyInsets(it) }}
      }} catch (_: Throwable) {{
        // Ignore OEM orientation/fullscreen restrictions.
      }}
    }}
  }}

  fun setMediaPlaybackState(
    active: Boolean,
    playing: Boolean,
    title: String,
    artist: String,
    album: String,
    durationMs: Long,
    positionMs: Long,
    playbackRate: Float,
    artworkUrl: String,
    artworkAuthHeader: String,
  ) {{
    mediaSessionAlive = active
    mediaPlaybackActive = active && playing
    MediaPlaybackService.updateArtworkAuthHeader(if (active) artworkAuthHeader else "")
    runOnUiThread {{
      if (active && playing) {{
        requestNotificationPermissionIfNeeded()
        findWebView(window.decorView)?.let {{ wv ->
          updateWebViewRendererPriority(true, wv)
          wv.onResume()
          wv.resumeTimers()
        }}
      }} else {{
        updateWebViewRendererPriority(active)
      }}
      try {{
        val useForegroundStart =
          active && playing && !MediaPlaybackService.isForeground && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O
        val intent = Intent(this, MediaPlaybackService::class.java).apply {{
          action = if (active) MediaPlaybackService.ACTION_UPDATE else MediaPlaybackService.ACTION_STOP
          putExtra(MediaPlaybackService.EXTRA_ACTIVE, active)
          putExtra(MediaPlaybackService.EXTRA_PLAYING, active && playing)
          putExtra(MediaPlaybackService.EXTRA_EXPECT_FOREGROUND, useForegroundStart)
          putExtra(MediaPlaybackService.EXTRA_TITLE, title)
          putExtra(MediaPlaybackService.EXTRA_ARTIST, artist)
          putExtra(MediaPlaybackService.EXTRA_ALBUM, album)
          putExtra(MediaPlaybackService.EXTRA_DURATION_MS, durationMs)
          putExtra(MediaPlaybackService.EXTRA_POSITION_MS, positionMs)
          putExtra(MediaPlaybackService.EXTRA_PLAYBACK_RATE, playbackRate)
          putExtra(MediaPlaybackService.EXTRA_ARTWORK_URL, artworkUrl)
        }}
        if (active) {{
          if (useForegroundStart) {{
            startForegroundService(intent)
          }} else {{
            startService(intent)
          }}
        }} else {{
          stopService(intent)
        }}
      }} catch (_: Throwable) {{
        // Ignore service start/stop restrictions on backgrounded OEM devices.
      }}
    }}
  }}

  fun setLauncherIconVariant(variant: String) {{
    val normalized = variant.trim().lowercase()
    if (ALIAS_SPECS.none {{ it.id == normalized }}) {{
      return
    }}
    runOnUiThread {{
      pendingIconVariant = normalized
      applyTaskDescriptionIcon(normalized)
      if (isFinishing || isDestroyed || !window.decorView.isShown) {{
        applyPendingLauncherAlias()
      }}
    }}
  }}

  override fun onPause() {{
    super.onPause()
    if (mediaPlaybackActive) {{
      // WryActivity.onPause() pauses the WebView, which throttles JS timers and media
      // decoding while backgrounded. Keep WebView and its renderer process active while
      // media playback is running so audio streams do not glitch or underrun.
      findWebView(window.decorView)?.let {{ wv ->
        updateWebViewRendererPriority(true, wv)
        wv.onResume()
        wv.resumeTimers()
      }}
    }}
  }}

  override fun onStop() {{
    super.onStop()
    applyPendingLauncherAlias()
  }}

  override fun onDestroy() {{
    mainHandler.removeCallbacks(unlockOrientationRunnable)
    ioExecutor.shutdownNow()
    try {{
      nativeOnMpvSurfaceDestroyed()
    }} catch (_: Throwable) {{
      // Ignore shutdown detach errors.
    }}
    mpvSurfaceView = null
    if (mediaSessionAlive || mediaPlaybackActive) {{
      mediaSessionAlive = false
      mediaPlaybackActive = false
      try {{
        stopService(Intent(this, MediaPlaybackService::class.java))
      }} catch (_: Throwable) {{
        // Ignore shutdown errors.
      }}
    }}
    if (activeRef?.get() === this) {{
      activeRef = null
    }}
    super.onDestroy()
  }}

  private fun requestNotificationPermissionIfNeeded() {{
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
    if (notificationPermissionRequested) return
    try {{
      if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) {{
        return
      }}
      notificationPermissionRequested = true
      requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), REQ_POST_NOTIFICATIONS)
    }} catch (_: Throwable) {{
      // Ignore permission request failures when activity is not foregrounded.
    }}
  }}

  private fun updateWebViewRendererPriority(keepImportant: Boolean, target: WebView? = null) {{
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
    try {{
      val wv = target ?: findWebView(window.decorView) ?: return
      if (keepImportant) {{
        wv.setRendererPriorityPolicy(WebView.RENDERER_PRIORITY_IMPORTANT, false)
      }} else {{
        wv.setRendererPriorityPolicy(WebView.RENDERER_PRIORITY_BOUND, true)
      }}
    }} catch (_: Throwable) {{
      // Ignore renderer priority policy errors on older WebView builds.
    }}
  }}

  private fun dispatchMediaControlToWebView(action: String, positionMs: Long) {{
    runOnUiThread {{
      if (isDestroyed) return@runOnUiThread
      val wv = findWebView(window.decorView) ?: return@runOnUiThread
      if (action != "pause") {{
        updateWebViewRendererPriority(true, wv)
        wv.onResume()
        wv.resumeTimers()
      }}
      val js = "window.__xmediaMediaControl && window.__xmediaMediaControl('$action', $positionMs);"
      try {{
        wv.evaluateJavascript(js, null)
      }} catch (_: Throwable) {{
        // Ignore evaluateJavascript errors.
      }}
    }}
  }}

  private fun findWebView(view: View?): WebView? {{
    if (view == null) return null
    if (view is WebView) return view
    if (view is ViewGroup) {{
      for (i in 0 until view.childCount) {{
        val found = findWebView(view.getChildAt(i))
        if (found != null) return found
      }}
    }}
    return null
  }}

  private fun applyTaskDescriptionIcon(variant: String) {{
    try {{
      val resId = resources.getIdentifier("ic_launcher_$variant", "mipmap", packageName)
      if (resId == 0) return
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {{
        setTaskDescription(
          ActivityManager.TaskDescription.Builder()
            .setIcon(resId)
            .build()
        )
      }} else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {{
        @Suppress("DEPRECATION")
        setTaskDescription(ActivityManager.TaskDescription(title?.toString(), resId))
      }}
    }} catch (_: Throwable) {{
      // Ignore non-fatal task description failures across OEM skins.
    }}
  }}

  private fun applyPendingLauncherAlias() {{
    val target = pendingIconVariant ?: return
    try {{
      val pm = packageManager
      val pkg = packageName
      val targetSpec = ALIAS_SPECS.firstOrNull {{ it.id == target }} ?: return
      val targetCn = ComponentName(pkg, "$pkg${{targetSpec.aliasSuffix}}")

      // Enable the newly selected launcher alias before disabling previous ones
      // so the package always exposes at least one enabled LAUNCHER component.
      if (!isAliasEffectivelyEnabled(pm, targetCn, targetSpec.defaultEnabled)) {{
        pm.setComponentEnabledSetting(
          targetCn,
          PackageManager.COMPONENT_ENABLED_STATE_ENABLED,
          PackageManager.DONT_KILL_APP,
        )
      }}

      for (spec in ALIAS_SPECS) {{
        if (spec.id == target) continue
        val otherCn = ComponentName(pkg, "$pkg${{spec.aliasSuffix}}")
        if (isAliasEffectivelyEnabled(pm, otherCn, spec.defaultEnabled)) {{
          pm.setComponentEnabledSetting(
            otherCn,
            PackageManager.COMPONENT_ENABLED_STATE_DISABLED,
            PackageManager.DONT_KILL_APP,
          )
        }}
      }}
      pendingIconVariant = null
    }} catch (_: Throwable) {{
      // Keep pendingIconVariant so the next onStop() can retry.
    }}
  }}

  private fun isAliasEffectivelyEnabled(
    pm: PackageManager,
    cn: ComponentName,
    defaultEnabled: Boolean,
  ): Boolean {{
    return when (pm.getComponentEnabledSetting(cn)) {{
      PackageManager.COMPONENT_ENABLED_STATE_ENABLED -> true
      PackageManager.COMPONENT_ENABLED_STATE_DISABLED,
      PackageManager.COMPONENT_ENABLED_STATE_DISABLED_USER,
      PackageManager.COMPONENT_ENABLED_STATE_DISABLED_UNTIL_USED -> false
      else -> defaultEnabled
    }}
  }}

  private data class IncomingFileRecord(
    val id: String,
    val filename: String,
    val tempPath: String,
    val mimeType: String,
    val sizeBytes: Long,
    val action: String,
  )

  private data class AliasSpec(
    val id: String,
    val aliasSuffix: String,
    val defaultEnabled: Boolean,
  )

  companion object {{
    @Volatile private var activeRef: WeakReference<MainActivity>? = null
    private const val REQ_POST_NOTIFICATIONS = 0x584D10
    private const val REQ_STORAGE_PERMISSION = 0x584D11
    private const val REQ_PICK_STORAGE_DIR = 0x584D12

    fun dispatchMediaControl(action: String, positionMs: Long) {{
      activeRef?.get()?.dispatchMediaControlToWebView(action, positionMs)
    }}
    private val ALIAS_SPECS = listOf(
      AliasSpec("cobalt", ".LauncherCobalt", true),
      AliasSpec("porcelain", ".LauncherPorcelain", false),
      AliasSpec("obsidian", ".LauncherObsidian", false),
      AliasSpec("monolith", ".LauncherMonolith", false),
    )
  }}
}}
"""


def write_notification_small_icon(main_dir: pathlib.Path) -> None:
    drawable_dir = main_dir / "res" / "drawable"
    drawable_dir.mkdir(parents=True, exist_ok=True)
    icon_xml = """<?xml version="1.0" encoding="utf-8"?>
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="24dp"
    android:height="24dp"
    android:viewportWidth="24"
    android:viewportHeight="24">
    <path
        android:fillColor="#FFFFFFFF"
        android:pathData="M12,3v10.55c-0.59,-0.34 -1.27,-0.55 -2,-0.55 -2.21,0 -4,1.79 -4,4s1.79,4 4,4 4,-1.79 4,-4V7h4V3h-6z" />
</vector>
"""
    (drawable_dir / "ic_stat_xmedia_music.xml").write_text(icon_xml, encoding="utf-8")


def write_proguard_rules(main_dir: pathlib.Path, pkg_name: str) -> None:
    app_dir = main_dir.parent.parent
    marker_start = "# BEGIN XMEDIA JNI KEEP RULES"
    marker_end = "# END XMEDIA JNI KEEP RULES"
    rules_block = f"""{marker_start}
# Preserve JNI entrypoints invoked from Rust mobile_ui.rs and Android MediaPlaybackService.
-keep class {pkg_name}.MainActivity {{
    public void setLauncherIconVariant(java.lang.String);
    public void setMediaPlaybackState(boolean, boolean, java.lang.String, java.lang.String, java.lang.String, long, long, float, java.lang.String, java.lang.String);
    public void setVideoFullscreen(boolean, java.lang.String);
    public void ensureMpvVideoSurface();
    public void setMpvVideoSurfaceVisible(boolean);
    public java.lang.String getPermissionsStatusJson();
    public void requestStoragePermission();
    public void requestNotificationPermission();
    public void launchDirectoryPicker();
    public java.lang.String pollDirectoryPickerResultJson();
    public java.lang.String getPendingIncomingFilesJson();
    public void removePendingIncomingFile(java.lang.String);
    public void scanMediaFile(java.lang.String);
    private native void nativeOnMpvSurfaceCreated(android.view.Surface);
    private native void nativeOnMpvSurfaceChanged(int, int);
    private native void nativeOnMpvSurfaceDestroyed();
    public static void dispatchMediaControl(java.lang.String, long);
}}
-keep class {pkg_name}.MediaPlaybackService {{ *; }}
{marker_end}
"""
    if app_dir.is_dir():
        (app_dir / "proguard-xmedia.pro").write_text(rules_block, encoding="utf-8")
        default_pro = app_dir / "proguard-rules.pro"
        if default_pro.is_file():
            existing = default_pro.read_text(encoding="utf-8")
            pattern = re.compile(
                rf"{re.escape(marker_start)}.*?{re.escape(marker_end)}\n?",
                re.DOTALL,
            )
            cleaned = pattern.sub("", existing).rstrip()
            merged = f"{cleaned}\n\n{rules_block}" if cleaned else rules_block
            default_pro.write_text(merged, encoding="utf-8")


def patch_main_activity(main_dir: pathlib.Path) -> None:
    candidates = list(main_dir.glob("**/MainActivity.kt"))
    if not candidates:
        raise FileNotFoundError(f"Could not find MainActivity.kt under {main_dir}")
    kt_path = candidates[0]
    existing = kt_path.read_text(encoding="utf-8")
    m = re.search(r"^\s*package\s+([\w.]+)", existing, re.MULTILINE)
    pkg_name = m.group(1) if m else "app.xmedia.client"
    has_edge_to_edge = "enableEdgeToEdge" in existing or "setLauncherIconVariant" in existing
    kt_path.write_text(
        build_main_activity_kotlin(pkg_name, has_edge_to_edge),
        encoding="utf-8",
    )
    service_path = kt_path.parent / "MediaPlaybackService.kt"
    service_path.write_text(
        build_media_playback_service_kotlin(pkg_name),
        encoding="utf-8",
    )
    write_notification_small_icon(main_dir)
    write_proguard_rules(main_dir, pkg_name)


def install_mpv_jni_libs(main_dir: pathlib.Path, mpv_jni_dir: pathlib.Path | None) -> int:
    if mpv_jni_dir is None or not mpv_jni_dir.is_dir():
        return 0
    abi_src = mpv_jni_dir / "arm64-v8a"
    if not abi_src.is_dir():
        abi_src = mpv_jni_dir
    so_files = sorted(p for p in abi_src.glob("*.so") if p.is_file())
    if not so_files:
        return 0
    dst_dir = main_dir / "jniLibs" / "arm64-v8a"
    dst_dir.mkdir(parents=True, exist_ok=True)
    for so in so_files:
        shutil.copyfile(so, dst_dir / so.name)
    return len(so_files)


def main() -> None:
    app_root = pathlib.Path(__file__).resolve().parent.parent
    parser = argparse.ArgumentParser(description="Configure XMedia Android launcher icons, libmpv SurfaceView, and manifest")
    parser.add_argument(
        "--android-main-dir",
        type=pathlib.Path,
        default=app_root / "gen" / "android" / "app" / "src" / "main",
    )
    parser.add_argument(
        "--icons-dir",
        type=pathlib.Path,
        default=app_root / "icons",
    )
    parser.add_argument(
        "--mpv-jni-dir",
        type=pathlib.Path,
        default=None,
        help="Optional directory containing prebuilt arm64-v8a libmpv/FFmpeg .so libraries",
    )
    args = parser.parse_args()

    main_dir: pathlib.Path = args.android_main_dir
    icons_dir: pathlib.Path = args.icons_dir
    mpv_jni_dir = args.mpv_jni_dir
    if mpv_jni_dir is None:
        env_dir = os.environ.get("XMEDIA_ANDROID_MPV_JNI_DIR", "").strip()
        if env_dir:
            mpv_jni_dir = pathlib.Path(env_dir)
    manifest_path = main_dir / "AndroidManifest.xml"
    if not manifest_path.is_file():
        raise FileNotFoundError(f"AndroidManifest.xml not found at {manifest_path}")

    write_icon_resources(main_dir, icons_dir)
    patch_android_manifest(manifest_path)
    patch_main_activity(main_dir)
    copied = install_mpv_jni_libs(main_dir, mpv_jni_dir)
    if copied:
        print(f"Installed {copied} prebuilt Android libmpv JNI libraries into jniLibs/arm64-v8a")


if __name__ == "__main__":
    main()
