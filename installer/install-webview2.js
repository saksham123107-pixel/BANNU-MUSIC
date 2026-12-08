// Install Microsoft's Edge WebView2 Evergreen runtime, if it is missing.
//
// Called from the MSI as a deferred custom action (see banu.wxs). Windows
// Installer has no "download and run an installer" primitive, so this is the
// standard JScript hook: fetch Microsoft's bootstrapper, run it silently, and
// never fail the install because of it — the app degrades to its native
// renderer rather than leaving the user with nothing.
//
// The bootstrapper is Microsoft's own signed binary; it is not redistributed
// in this MSI.

var BOOTSTRAPPER_URL = "https://go.microsoft.com/fwlink/p/?LinkId=2124703"; // Evergreen x64 online installer
var LOG_PATH = "BANU-MUSIC-webview2.log";

function InstallWebView2() {
    var shell = null;
    var fso = null;
    var log = null;

    try {
        shell = new ActiveXObject("WScript.Shell");
        fso = new ActiveXObject("Scripting.FileSystemObject");

        var temp = shell.ExpandEnvironmentStrings("%TEMP%");
        var target = temp + "\\MicrosoftEdgeWebview2Setup.exe";

        var step = "downloading " + BOOTSTRAPPER_URL;
        var downloader = "powershell -NoProfile -ExecutionPolicy Bypass -Command \"" +
            "$ProgressPreference='SilentlyContinue';" +
            "try { Invoke-WebRequest -Uri '" + BOOTSTRAPPER_URL + "' -OutFile '" + target + "' -UseBasicParsing } " +
            "catch { exit 1 }\"";

        if (shell.Run(downloader, 0, true) === 0 && fso.FileExists(target)) {
            step = "running the WebView2 bootstrapper";
            // /silent /install is documented for the Evergreen standalone+online installers.
            shell.Run("\"" + target + "\" /silent /install", 0, true);
        }

        log = fso.OpenTextFile(temp + "\\" + LOG_PATH, 2, true);
        log.WriteLine("BANU MUSIC installer: " + step + " — done (non-fatal).");
        log.Close();
    } catch (e) {
        try {
            if (log) { log.WriteLine("BANU MUSIC installer: WebView2 step skipped: " + e.message); log.Close(); }
        } catch (ignored) {
            // Nothing else we can do; the app still installs.
        }
    }

    // Exit code 0 always: a missing runtime is not a failed installation.
    return 0;
}
