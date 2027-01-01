pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import Quickshell.Wayland

ShellRoot {
    id: root

    property bool open: false
    property string gameTitle: "Juego"
    property string primaryOutput: ""
    property string profileLabel: "Monitor"
    property string musicLabel: "Música"
    property string desktopModeLabel: "Cambiar a Escritorio"
    property bool cursorOn: false
    property bool sfPlaying: false
    property string sfTrack: ""
    property int sfVolPct: 100
    property string pendingConfirmId: ""

    // Estado vivo de sane-rec
    property bool recAvailable: false
    property bool recRunning: false
    property bool recRecording: false
    property bool recCaptureDesktop: true
    property bool recCaptureMic: false
    property int recDurationSecs: 30
    property int recBufferSecs: 0
    property int recMaxMemoryMb: 150
    property real recRamMb: 0
    property int recElapsedSecs: 0

    // Estado vivo de Vesktop
    property bool vesktopConnected: false
    property bool vesktopInVoice: false
    property string vesktopChannel: ""
    property bool vesktopMute: false
    property bool vesktopDeaf: false

    // Audio del sistema
    property bool sysAudioAvailable: true
    property int sysVolPct: 50
    property bool sysMuted: false
    property string sysSinkLabel: ""
    property int sysSinkCount: 1

    // Toast estilo Nintendo Switch (arriba-izquierda)
    property bool toastVisible: false
    property string toastTitle: ""
    property string toastSub: ""
    property string toastTone: "saved" // saving | saved | error | recording

    // Nuevas propiedades requeridas por la especificación
    property var controllers: []
    property bool batteryAvailable: false
    property int batteryPct: 50
    property bool batteryCharging: false
    property bool brightnessAvailable: false
    property int brightnessPct: 50
    property bool sfxMuted: false
    property bool hasActiveSession: true
    property int activeTab: 0 // 0=Rápido, 1=Mandos, 2=Media, 3=Energía
    property string clockText: ""
    property string selectedActionId: "resume"
    property string pepomoteMode: ""
    property var pepomotePlayers: []

    readonly property var tabNames: ["Rápido", "Mandos", "Media", "Energía"]

    Timer {
        interval: 10000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: {
            const d = new Date();
            const hh = String(d.getHours()).padStart(2, "0");
            const mm = String(d.getMinutes()).padStart(2, "0");
            root.clockText = hh + ":" + mm;
        }
    }

    function formatElapsed(secs) {
        const s = Math.max(0, Math.floor(secs || 0));
        const mm = String(Math.floor(s / 60)).padStart(2, "0");
        const ss = String(s % 60).padStart(2, "0");
        return mm + ":" + ss;
    }

    function saveClipLabel() {
        if (root.recRunning && root.recBufferSecs > 0 && root.recBufferSecs < root.recDurationSecs) {
            return "Guardar " + root.recBufferSecs + " s";
        }
        return "Guardar " + root.recDurationSecs + " s";
    }

    function toastAccent() {
        if (root.toastTone === "saved") return "#84D9A6";
        if (root.toastTone === "error" || root.toastTone === "recording") return "#E56B73";
        return "#C9A9F0";
    }

    // Matriz determinista de filas por ID para currentTabRows()
    function currentTabRows() {
        let rows = [];
        if (root.activeTab === 0) {
            rows.push(["resume"]);
            if (root.hasActiveSession) {
                rows.push(["close-session"]);
            }
            rows.push(["sys-vol-down", "sys-mute", "sys-vol-up"]);
            rows.push(["sys-sink-next"]);
            if (root.brightnessAvailable) {
                rows.push(["bright-down", "bright-up"]);
            }
            rows.push(["profile", "cursor"]);
            rows.push(["sfx-toggle"]);
        } else if (root.activeTab === 1) {
            const ctrlList = Array.isArray(root.controllers) ? root.controllers : [];
            for (let i = 0; i < 4; i++) {
                const c = ctrlList[i];
                if (c && (c.connected || c.name)) {
                    rows.push(["identify-p" + i]);
                }
            }
            rows.push(["pepomote"]);
        } else if (root.activeTab === 2) {
            rows.push(["rec-save", "rec-toggle"]);
            rows.push(["rec-replay-toggle"]);
            rows.push(["rec-toggle-desktop", "rec-toggle-mic"]);
            rows.push(["vesktop-mute", "vesktop-deaf", root.vesktopInVoice ? "vesktop-disconnect" : "vesktop-focus"]);
            rows.push(["sf-prev", "sf-toggle", "sf-next"]);
            rows.push(["sf-vol-down", "sf-vol-up"]);
        } else if (root.activeTab === 3) {
            rows.push(["mode-all"]);
            rows.push(["suspend", "reboot"]);
            rows.push(["poweroff", "quit"]);
        }
        return rows;
    }

    function emitAction(actionId) {
        const twoTouchList = ["close-session", "suspend", "reboot", "poweroff"];
        if (twoTouchList.indexOf(actionId) >= 0) {
            if (root.pendingConfirmId !== actionId) {
                root.pendingConfirmId = actionId;
                if (!root.sfxMuted) console.log("SANE_QAM_SFX:move");
                return;
            }
        }
        root.pendingConfirmId = "";
        if (actionId !== "resume") {
            if (!root.sfxMuted) console.log("SANE_QAM_SFX:confirm");
        }
        console.log("SANE_QAM_ACTION:" + actionId);
    }

    function applyStateJson(raw) {
        try {
            const s = JSON.parse(raw);
            if (typeof s.gameTitle === "string" && s.gameTitle.length > 0) root.gameTitle = s.gameTitle;
            if (typeof s.primaryOutput === "string" && s.primaryOutput.length > 0) root.primaryOutput = s.primaryOutput;
            if (typeof s.profileLabel === "string") root.profileLabel = s.profileLabel;
            root.musicLabel = (s.musicLabel && String(s.musicLabel).trim()) ? s.musicLabel : "Música";
            root.desktopModeLabel = (s.desktopModeLabel && String(s.desktopModeLabel).trim()) ? s.desktopModeLabel : "Salir a Escritorio";
            if (typeof s.cursorOn === "boolean") root.cursorOn = s.cursorOn;
            if (typeof s.sfPlaying === "boolean") root.sfPlaying = s.sfPlaying;
            if (typeof s.sfTrack === "string") root.sfTrack = s.sfTrack;
            if (typeof s.sfVolPct === "number") root.sfVolPct = Math.round(s.sfVolPct);
            if (typeof s.recAvailable === "boolean") root.recAvailable = s.recAvailable;
            if (typeof s.recRunning === "boolean") root.recRunning = s.recRunning;
            if (typeof s.recRecording === "boolean") root.recRecording = s.recRecording;
            if (typeof s.recCaptureDesktop === "boolean") root.recCaptureDesktop = s.recCaptureDesktop;
            if (typeof s.recCaptureMic === "boolean") root.recCaptureMic = s.recCaptureMic;
            if (typeof s.recDurationSecs === "number") root.recDurationSecs = Math.round(s.recDurationSecs);
            if (typeof s.recBufferSecs === "number") root.recBufferSecs = Math.round(s.recBufferSecs);
            if (typeof s.recMaxMemoryMb === "number") root.recMaxMemoryMb = Math.round(s.recMaxMemoryMb);
            if (typeof s.recRamMb === "number") root.recRamMb = s.recRamMb;
            if (typeof s.recElapsedSecs === "number") root.recElapsedSecs = Math.round(s.recElapsedSecs);
            if (typeof s.vesktopConnected === "boolean") root.vesktopConnected = s.vesktopConnected;
            if (typeof s.vesktopInVoice === "boolean") root.vesktopInVoice = s.vesktopInVoice;
            if (typeof s.vesktopChannel === "string") root.vesktopChannel = s.vesktopChannel;
            if (typeof s.vesktopMute === "boolean") root.vesktopMute = s.vesktopMute;
            if (typeof s.vesktopDeaf === "boolean") root.vesktopDeaf = s.vesktopDeaf;
            if (typeof s.sysAudioAvailable === "boolean") root.sysAudioAvailable = s.sysAudioAvailable;
            if (typeof s.sysVolPct === "number") root.sysVolPct = Math.round(s.sysVolPct);
            if (typeof s.sysMuted === "boolean") root.sysMuted = s.sysMuted;
            if (typeof s.sysSinkLabel === "string") root.sysSinkLabel = s.sysSinkLabel;
            if (typeof s.sysSinkCount === "number") root.sysSinkCount = Math.round(s.sysSinkCount);

            // Nuevos campos
            if (Array.isArray(s.controllers)) root.controllers = s.controllers;
            if (typeof s.pepomoteMode === "string") root.pepomoteMode = s.pepomoteMode;
            if (Array.isArray(s.pepomotePlayers)) root.pepomotePlayers = s.pepomotePlayers;
            if (typeof s.batteryAvailable === "boolean") root.batteryAvailable = s.batteryAvailable;
            if (typeof s.batteryPct === "number") root.batteryPct = Math.round(s.batteryPct);
            if (typeof s.batteryCharging === "boolean") root.batteryCharging = s.batteryCharging;
            if (typeof s.brightnessAvailable === "boolean") root.brightnessAvailable = s.brightnessAvailable;
            if (typeof s.brightnessPct === "number") root.brightnessPct = Math.round(s.brightnessPct);
            if (typeof s.sfxMuted === "boolean") root.sfxMuted = s.sfxMuted;
            if (typeof s.hasActiveSession === "boolean") root.hasActiveSession = s.hasActiveSession;

            // Ajustar selectedActionId si ya no existe en currentTabRows()
            const rows = root.currentTabRows();
            let found = false;
            for (let r = 0; r < rows.length; r++) {
                if (rows[r].indexOf(root.selectedActionId) >= 0) {
                    found = true;
                    break;
                }
            }
            if (!found && rows.length > 0 && rows[0].length > 0) {
                root.selectedActionId = rows[0][0];
            }
        } catch (e) {
            console.log("SANE_QAM_ERR:" + e);
        }
    }

    function setActiveTab(idx) {
        const nextTab = ((idx % 4) + 4) % 4;
        root.activeTab = nextTab;
        root.pendingConfirmId = "";
        const rows = root.currentTabRows();
        if (rows.length > 0 && rows[0].length > 0) {
            root.selectedActionId = rows[0][0];
        } else {
            root.selectedActionId = "resume";
        }
        narrowFlick.contentY = 0;
        if (!root.sfxMuted) console.log("SANE_QAM_SFX:move");
    }

    function handleNav(action) {
        if (!root.open) return;
        const rows = root.currentTabRows();
        let rIdx = -1;
        let cIdx = -1;
        for (let r = 0; r < rows.length; r++) {
            const c = rows[r].indexOf(root.selectedActionId);
            if (c >= 0) { rIdx = r; cIdx = c; break; }
        }
        if (rIdx < 0 && rows.length > 0 && rows[0].length > 0) {
            rIdx = 0; cIdx = 0;
            root.selectedActionId = rows[0][0];
        }

        const prevAction = root.selectedActionId;

        if (action === "lb") {
            setActiveTab(root.activeTab - 1);
            return;
        } else if (action === "rb") {
            setActiveTab(root.activeTab + 1);
            return;
        } else if (action === "right") {
            if (rIdx >= 0 && cIdx + 1 < rows[rIdx].length) {
                root.selectedActionId = rows[rIdx][cIdx + 1];
            }
        } else if (action === "left") {
            if (rIdx >= 0 && cIdx > 0) {
                root.selectedActionId = rows[rIdx][cIdx - 1];
            }
        } else if (action === "down") {
            if (rIdx + 1 < rows.length) {
                const next = rows[rIdx + 1];
                const ratio = rows[rIdx].length > 1 ? cIdx / (rows[rIdx].length - 1) : 0;
                const nc = next.length > 1 ? Math.round(ratio * (next.length - 1)) : 0;
                root.selectedActionId = next[Math.min(next.length - 1, nc)];
            }
        } else if (action === "up") {
            if (rIdx > 0) {
                const prev = rows[rIdx - 1];
                const ratio = rows[rIdx].length > 1 ? cIdx / (rows[rIdx].length - 1) : 0;
                const pc = prev.length > 1 ? Math.round(ratio * (prev.length - 1)) : 0;
                root.selectedActionId = prev[Math.min(prev.length - 1, pc)];
            }
        } else if (action === "confirm") {
            emitAction(root.selectedActionId);
            return;
        } else if (action === "back") {
            emitAction("resume");
            return;
        }

        if (root.selectedActionId !== prevAction) {
            root.pendingConfirmId = "";
            if (!root.sfxMuted) console.log("SANE_QAM_SFX:move");
        }
    }

    function targetScreen() {
        const screens = Quickshell.screens;
        for (let i = 0; i < screens.length; i++) {
            if (screens[i].name === root.primaryOutput) return screens[i];
        }
        for (let i = 0; i < screens.length; i++) {
            if (screens[i].width >= screens[i].height) return screens[i];
        }
        return screens.length > 0 ? screens[0] : null;
    }

    Timer {
        id: toastTimer
        interval: 3200
        repeat: false
        onTriggered: root.toastVisible = false
    }

    IpcHandler {
        target: "qam"

        function openPanel(stateJson: string) {
            root.applyStateJson(stateJson);
            root.activeTab = 0;
            root.pendingConfirmId = "";
            const rows = root.currentTabRows();
            if (rows.length > 0 && rows[0].length > 0) {
                root.selectedActionId = rows[0][0];
            } else {
                root.selectedActionId = "resume";
            }
            narrowFlick.contentY = 0;
            root.open = true;
            console.log("SANE_QAM_STATE:OPEN");
        }

        function setState(stateJson: string) {
            root.applyStateJson(stateJson);
        }

        function closePanel() {
            root.pendingConfirmId = "";
            root.open = false;
            console.log("SANE_QAM_STATE:CLOSED");
        }

        function nav(action: string) {
            root.handleNav(action);
        }

        function showToast(title: string, subtitle: string, tone: string) {
            root.toastTitle = title;
            root.toastSub = subtitle;
            root.toastTone = tone || "saved";
            root.toastVisible = true;
            toastTimer.restart();
        }
    }

    // Componente QamBtn exacto según especificación
    component QamBtn: Rectangle {
        id: btnRoot
        required property string actionId
        property bool compact: false

        readonly property bool focused: root.selectedActionId === actionId
        readonly property bool isPending: root.pendingConfirmId === actionId

        // Mapeo dinámico de texto y tono según actionId
        readonly property string computedLabel: {
            if (actionId === "resume") return "Volver a " + root.gameTitle;
            if (actionId === "close-session") return isPending ? "¿Confirmar?" : "Cerrar juego actual";
            if (actionId === "sys-vol-down") return "Vol −5%";
            if (actionId === "sys-mute") return root.sysMuted ? "MUTE (" + root.sysVolPct + "%)" : ("Vol " + root.sysVolPct + "%");
            if (actionId === "sys-vol-up") return "Vol +5%";
            if (actionId === "sys-sink-next") return root.sysSinkLabel.length > 0 ? ("Salida: " + root.sysSinkLabel) : "Cambiar salida";
            if (actionId === "bright-down") return "Brillo −10%";
            if (actionId === "bright-up") return "Brillo +10%";
            if (actionId === "profile") return "Interfaz: " + root.profileLabel;
            if (actionId === "cursor") return "Cursor: " + (root.cursorOn ? "ON" : "OFF");
            if (actionId === "sfx-toggle") return "Sonidos UI: " + (root.sfxMuted ? "OFF" : "ON");
            if (actionId.indexOf("identify-p") === 0) return "Identificar";
            if (actionId === "pepomote") return "Mando móvil (PepoMote)";
            if (actionId === "rec-save") return root.saveClipLabel();
            if (actionId === "rec-toggle") return root.recRecording ? ("■ Parar " + root.formatElapsed(root.recElapsedSecs)) : "● Grabar";
            if (actionId === "rec-replay-toggle") return root.recRunning ? ("Repetición: ON (" + root.recBufferSecs + "/" + root.recDurationSecs + " s)") : "Repetición: OFF";
            if (actionId === "rec-toggle-desktop") return root.recCaptureDesktop ? "Audio juego: ON" : "Audio juego: OFF";
            if (actionId === "rec-toggle-mic") return root.recCaptureMic ? "Micrófono clip: ON" : "Micrófono clip: OFF";
            if (actionId === "vesktop-mute") return !root.vesktopConnected ? "Micrófono" : (root.vesktopMute ? "Mic: MUTE" : "Mic: ON");
            if (actionId === "vesktop-deaf") return !root.vesktopConnected ? "Audio" : (root.vesktopDeaf ? "Audio: DEAF" : "Audio: ON");
            if (actionId === "vesktop-disconnect") return "Colgar";
            if (actionId === "vesktop-focus") return "Abrir chat";
            if (actionId === "sf-prev") return "Anterior";
            if (actionId === "sf-toggle") return root.sfPlaying ? "Pausar" : "Reproducir";
            if (actionId === "sf-next") return "Siguiente";
            if (actionId === "sf-vol-down") return "Vol −5%";
            if (actionId === "sf-vol-up") return "Vol +5% (" + root.sfVolPct + "%)";
            if (actionId === "mode-all") return root.desktopModeLabel;
            if (actionId === "suspend") return isPending ? "¿Confirmar?" : "Suspender";
            if (actionId === "reboot") return isPending ? "¿Confirmar?" : "Reiniciar";
            if (actionId === "poweroff") return isPending ? "¿Confirmar?" : "Apagar";
            if (actionId === "quit") return "Salir de consola";
            return actionId;
        }

        readonly property string computedTone: {
            if (isPending) return "danger";
            if (actionId === "close-session" || actionId === "poweroff") return "danger";
            if (actionId === "sys-mute" && root.sysMuted) return "danger";
            if (actionId === "vesktop-mute" && root.vesktopConnected && root.vesktopMute) return "danger";
            if (actionId === "vesktop-deaf" && root.vesktopConnected && root.vesktopDeaf) return "danger";
            if (actionId === "vesktop-disconnect") return "danger";
            if (actionId === "rec-save") return "grape";
            if (actionId === "rec-toggle" && root.recRecording) return "danger";
            if (actionId === "rec-replay-toggle" && root.recRunning) return "mint";
            if (actionId === "rec-toggle-desktop") return root.recCaptureDesktop ? "mint" : "danger";
            if (actionId === "rec-toggle-mic" && root.recCaptureMic) return "mint";
            if (actionId === "resume") return "primary";
            return "neutral";
        }

        Layout.fillWidth: true
        implicitHeight: compact ? 40 : 44
        radius: 11
        color: {
            if (focused) {
                if (computedTone === "danger") return "#E56B73";
                return "#F2EDE4";
            }
            if (btnMa.containsMouse) return "#272430";
            if (computedTone === "danger") return "#3C1E24";
            if (computedTone === "mint") return "#1B3025";
            if (computedTone === "grape" || computedTone === "primary") return "#362250";
            return "#1E1C24";
        }
        border.color: {
            if (focused) return "#6E3EA1";
            if (computedTone === "danger") return "#E56B7366";
            if (computedTone === "mint") return "#84D9A666";
            if (computedTone === "grape" || computedTone === "primary") return "#C9A9F055";
            return "#2E2A38";
        }
        border.width: focused ? 2 : 1

        Text {
            anchors.verticalCenter: parent.verticalCenter
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.leftMargin: btnRoot.compact ? 8 : 12
            anchors.rightMargin: btnRoot.compact ? 8 : 12
            horizontalAlignment: btnRoot.compact ? Text.AlignHCenter : Text.AlignLeft
            text: btnRoot.computedLabel
            color: {
                if (btnRoot.focused) return "#221730";
                if (btnRoot.computedTone === "danger") return "#FDE0E3";
                if (btnRoot.computedTone === "mint") return "#D5F3E0";
                if (btnRoot.computedTone === "grape" || btnRoot.computedTone === "primary") return "#EFE4FA";
                return "#F2EDE4";
            }
            font.pixelSize: btnRoot.compact ? 12 : 13
            font.bold: true
            elide: Text.ElideRight
        }

        MouseArea {
            id: btnMa
            anchors.fill: parent
            hoverEnabled: true
            onEntered: {
                root.selectedActionId = btnRoot.actionId;
                root.pendingConfirmId = "";
            }
            onClicked: root.emitAction(btnRoot.actionId)
        }
    }

    // ── 2. Drawer Lateral Derecho QAM estilo Steam Deck / Xbox Guide ─
    PanelWindow {
        id: panel
        screen: root.targetScreen()
        visible: root.open
        color: "transparent"

        anchors {
            top: true
            bottom: true
            left: true
            right: true
        }

        WlrLayershell.layer: WlrLayer.Overlay
        WlrLayershell.namespace: "sane-console:qam"
        WlrLayershell.exclusionMode: ExclusionMode.Ignore
        WlrLayershell.keyboardFocus: root.open ? WlrKeyboardFocus.Exclusive : WlrKeyboardFocus.None

        // Scrim oscuro transparente clickeable
        Rectangle {
            anchors.fill: parent
            color: "#A60B0A0F"
            MouseArea {
                anchors.fill: parent
                onClicked: root.emitAction("resume")
            }
        }

        // Tarjeta Drawer Lateral Derecho
        Rectangle {
            id: card
            anchors {
                top: parent.top
                bottom: parent.bottom
                right: parent.right
                topMargin: 16
                bottomMargin: 16
                rightMargin: 16
            }
            width: Math.min(parent.width - 24, 440)
            radius: 22
            color: "#F7151419"
            border.color: "#2E2A38"
            border.width: 1
            focus: root.open
            clip: true

            Keys.onPressed: (event) => {
                if (event.key === Qt.Key_Up) { root.handleNav("up"); event.accepted = true; }
                else if (event.key === Qt.Key_Down) { root.handleNav("down"); event.accepted = true; }
                else if (event.key === Qt.Key_Left) { root.handleNav("left"); event.accepted = true; }
                else if (event.key === Qt.Key_Right) { root.handleNav("right"); event.accepted = true; }
                else if (event.key === Qt.Key_Tab || event.key === Qt.Key_E) { root.handleNav("rb"); event.accepted = true; }
                else if (event.key === Qt.Key_Backtab || event.key === Qt.Key_Q) { root.handleNav("lb"); event.accepted = true; }
                else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Space) {
                    root.handleNav("confirm"); event.accepted = true;
                } else if (event.key === Qt.Key_Escape || event.key === Qt.Key_F12) {
                    root.handleNav("back"); event.accepted = true;
                }
            }

            // Absorbe clics dentro
            MouseArea { anchors.fill: parent }

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 16
                spacing: 12

                // Cabecera compacta en 2 filas (título completo + pills debajo)
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 8

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10

                        Text {
                            Layout.fillWidth: true
                            text: root.gameTitle
                            color: "#F2EDE4"
                            font.pixelSize: 20
                            font.bold: true
                            elide: Text.ElideRight
                        }

                        // Botón circular ×
                        Rectangle {
                            width: 36; height: 36; radius: 18
                            color: closeArea.containsMouse ? "#312D3C" : "#1E1C24"
                            border.color: "#2E2A38"
                            border.width: 1
                            Text {
                                anchors.centerIn: parent
                                text: "×"
                                color: "#F2EDE4"
                                font.pixelSize: 18
                            }
                            MouseArea {
                                id: closeArea
                                anchors.fill: parent
                                hoverEnabled: true
                                onClicked: root.emitAction("resume")
                            }
                        }
                    }

                    Flow {
                        Layout.fillWidth: true
                        spacing: 6

                        Text {
                            height: 22
                            verticalAlignment: Text.AlignVCenter
                            text: root.clockText
                            color: "#F2EDE4"
                            font.pixelSize: 12
                            font.bold: true
                        }

                        // Pill de mandos conectados
                        Rectangle {
                            visible: root.controllers.length > 0 || (Array.isArray(root.pepomotePlayers) && root.pepomotePlayers.length > 0)
                            color: "#1E1C24"
                            border.color: "#2E2A38"
                            border.width: 1
                            radius: 999
                            implicitHeight: 22
                            implicitWidth: ctrlPillTxt.implicitWidth + 14
                            Text {
                                id: ctrlPillTxt
                                anchors.centerIn: parent
                                property var cList: Array.isArray(root.controllers) ? root.controllers : []
                                property var pmList: Array.isArray(root.pepomotePlayers) ? root.pepomotePlayers : []
                                property var p1: cList.length > 0 ? cList[0] : null
                                property string battStr: (p1 && typeof p1.batteryPct === "number") ? (" · P1 " + Math.round(p1.batteryPct) + "%") : ""
                                text: {
                                    if (cList.length > 0 && pmList.length > 0) {
                                        return (cList.length === 1 ? "1 mando" : cList.length + " mandos") + " · " +
                                               (pmList.length === 1 ? "1 móvil" : pmList.length + " móviles");
                                    }
                                    if (cList.length > 0) return (cList.length === 1 ? "1 mando" : cList.length + " mandos") + battStr;
                                    if (pmList.length > 0) return pmList.length === 1 ? "1 móvil" : pmList.length + " móviles";
                                    return "";
                                }
                                color: "#C9A9F0"
                                font.pixelSize: 10
                                font.bold: true
                            }
                        }

                        // Pill batería portátil
                        Rectangle {
                            visible: root.batteryAvailable
                            color: "#1E1C24"
                            border.color: root.batteryCharging ? "#84D9A6" : (root.batteryPct <= 20 ? "#E56B73" : "#2E2A38")
                            border.width: 1
                            radius: 999
                            implicitHeight: 22
                            implicitWidth: battPillTxt.implicitWidth + 14
                            Text {
                                id: battPillTxt
                                anchors.centerIn: parent
                                text: root.batteryPct + "%"
                                color: root.batteryPct <= 20 ? "#FDE0E3" : "#F2EDE4"
                                font.pixelSize: 10
                                font.bold: true
                            }
                        }

                        // Pill de voz Vesktop
                        Rectangle {
                            visible: root.vesktopInVoice && root.vesktopChannel.length > 0
                            color: "#1B3025"
                            border.color: "#84D9A666"
                            border.width: 1
                            radius: 999
                            implicitHeight: 22
                            implicitWidth: Math.min(200, voxTxt.implicitWidth + 14)
                            Text {
                                id: voxTxt
                                anchors.centerIn: parent
                                text: "En voz · " + root.vesktopChannel
                                color: "#D5F3E0"
                                font.pixelSize: 10
                                font.bold: true
                                elide: Text.ElideRight
                                width: Math.min(180, implicitWidth)
                            }
                        }

                        // Pill REC
                        Rectangle {
                            visible: root.recRecording
                            color: "#3C1E24"
                            border.color: "#E56B7366"
                            border.width: 1
                            radius: 999
                            implicitHeight: 22
                            implicitWidth: recPillTxt.implicitWidth + 14
                            Text {
                                id: recPillTxt
                                anchors.centerIn: parent
                                text: "● REC " + root.formatElapsed(root.recElapsedSecs)
                                color: "#FDE0E3"
                                font.pixelSize: 10
                                font.bold: true
                            }
                        }
                    }
                }

                // Barra de 4 pestañas
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 4

                    Repeater {
                        model: root.tabNames

                        delegate: Rectangle {
                            id: tabItem
                            required property int index
                            required property string modelData

                            Layout.fillWidth: true
                            implicitHeight: 36
                            radius: 10
                            color: root.activeTab === tabItem.index ? "#F2EDE4" : "#1E1C24"
                            border.color: root.activeTab === tabItem.index ? "#F2EDE4" : "#2E2A38"
                            border.width: 1

                            Text {
                                anchors.centerIn: parent
                                text: tabItem.modelData
                                color: root.activeTab === tabItem.index ? "#221730" : "#B8B1C4"
                                font.pixelSize: 12
                                font.bold: true
                            }

                            MouseArea {
                                anchors.fill: parent
                                hoverEnabled: true
                                onClicked: root.setActiveTab(tabItem.index)
                            }
                        }
                    }
                }

                // Cuerpo en Flickable
                Flickable {
                    id: narrowFlick
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    contentWidth: width
                    contentHeight: tabContentCol.implicitHeight
                    interactive: contentHeight > height
                    clip: true

                    ColumnLayout {
                        id: tabContentCol
                        width: narrowFlick.width
                        spacing: 12

                        // ── PESTAÑA 0: RÁPIDO ──────────────────
                        ColumnLayout {
                            visible: root.activeTab === 0
                            Layout.fillWidth: true
                            spacing: 8

                            QamBtn { actionId: "resume" }
                            QamBtn { visible: root.hasActiveSession; actionId: "close-session" }

                            // Audio del sistema
                            Text {
                                text: "Audio del sistema"
                                color: "#B8B1C4"
                                font.pixelSize: 11
                                font.bold: true
                                Layout.topMargin: 4
                                Layout.leftMargin: 2
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                QamBtn { actionId: "sys-vol-down"; compact: true }
                                QamBtn { actionId: "sys-mute"; compact: true }
                                QamBtn { actionId: "sys-vol-up"; compact: true }
                            }
                            QamBtn { actionId: "sys-sink-next"; compact: true }

                            // Pantalla y brillo (si disponible)
                            ColumnLayout {
                                visible: root.brightnessAvailable
                                Layout.fillWidth: true
                                spacing: 6
                                Layout.topMargin: 4

                                Text {
                                    text: "Pantalla · Brillo " + root.brightnessPct + "%"
                                    color: "#B8B1C4"
                                    font.pixelSize: 11
                                    font.bold: true
                                    Layout.leftMargin: 2
                                }
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 6
                                    QamBtn { actionId: "bright-down"; compact: true }
                                    QamBtn { actionId: "bright-up"; compact: true }
                                }
                            }

                            // Consola
                            Text {
                                text: "Consola"
                                color: "#B8B1C4"
                                font.pixelSize: 11
                                font.bold: true
                                Layout.topMargin: 4
                                Layout.leftMargin: 2
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                QamBtn { actionId: "profile"; compact: true }
                                QamBtn { actionId: "cursor"; compact: true }
                            }
                            QamBtn { actionId: "sfx-toggle"; compact: true }
                        }

                        // ── PESTAÑA 1: MANDOS ──────────────────
                        ColumnLayout {
                            visible: root.activeTab === 1
                            Layout.fillWidth: true
                            spacing: 8

                            Repeater {
                                model: 4

                                delegate: ColumnLayout {
                                    id: slotItem
                                    required property int index
                                    Layout.fillWidth: true
                                    spacing: 0

                                    property var cList: Array.isArray(root.controllers) ? root.controllers : []
                                    property var ctrl: cList[slotItem.index] || null
                                    property bool isConnected: ctrl !== null && (ctrl.connected || (ctrl.name && ctrl.name.length > 0))
                                    property bool hasBatt: ctrl !== null && typeof ctrl.batteryPct === "number"
                                    property int battVal: hasBatt ? Math.max(0, Math.min(100, Math.round(ctrl.batteryPct))) : 0
                                    property string connBadge: {
                                        if (!ctrl || !ctrl.connection) return "—";
                                        const c = String(ctrl.connection).toLowerCase();
                                        if (c === "usb") return "USB";
                                        if (c === "bluetooth") return "BT";
                                        if (c === "virtual") return "Virtual";
                                        return c.toUpperCase();
                                    }

                                    // Si ocupado: tarjeta visual con slot P1..P4
                                    Rectangle {
                                        visible: slotItem.isConnected
                                        Layout.fillWidth: true
                                        implicitHeight: 74
                                        radius: 12
                                        color: "#1E1C24"
                                        border.color: "#2E2A38"
                                        border.width: 1

                                        RowLayout {
                                            anchors.fill: parent
                                            anchors.margins: 10
                                            spacing: 10

                                            // Badge P1..P4
                                            Rectangle {
                                                width: 32; height: 32; radius: 16
                                                color: {
                                                    if (slotItem.index === 0) return "#84D9A6";
                                                    if (slotItem.index === 1) return "#C9A9F0";
                                                    if (slotItem.index === 2) return "#E56B73";
                                                    return "#E9C46A";
                                                }
                                                Text {
                                                    anchors.centerIn: parent
                                                    text: "P" + (slotItem.index + 1)
                                                    color: "#1B1722"
                                                    font.pixelSize: 12
                                                    font.bold: true
                                                }
                                            }

                                            ColumnLayout {
                                                Layout.fillWidth: true
                                                spacing: 4
                                                RowLayout {
                                                    Layout.fillWidth: true
                                                    spacing: 6
                                                    Text {
                                                        Layout.fillWidth: true
                                                        text: (slotItem.ctrl && slotItem.ctrl.name) ? slotItem.ctrl.name : ("Mando P" + (slotItem.index + 1))
                                                        color: "#F2EDE4"
                                                        font.pixelSize: 13
                                                        font.bold: true
                                                        elide: Text.ElideRight
                                                    }
                                                    Rectangle {
                                                        color: "#272430"
                                                        border.color: "#2E2A38"
                                                        border.width: 1
                                                        radius: 4
                                                        implicitHeight: 18
                                                        implicitWidth: typeTxt.implicitWidth + 8
                                                        Text {
                                                            id: typeTxt
                                                            anchors.centerIn: parent
                                                            text: slotItem.connBadge
                                                            color: "#C9A9F0"
                                                            font.pixelSize: 9
                                                            font.bold: true
                                                        }
                                                    }
                                                }
                                                RowLayout {
                                                    Layout.fillWidth: true
                                                    spacing: 6
                                                    Rectangle {
                                                        visible: slotItem.hasBatt
                                                        Layout.fillWidth: true
                                                        implicitHeight: 5
                                                        radius: 3
                                                        color: "#312D3C"
                                                        Rectangle {
                                                            anchors.left: parent.left
                                                            anchors.top: parent.top
                                                            anchors.bottom: parent.bottom
                                                            width: Math.max(4, parent.width * (slotItem.battVal / 100.0))
                                                            radius: 3
                                                            color: (!slotItem.ctrl || !slotItem.ctrl.charging) && slotItem.battVal <= 20 ? "#E56B73" : "#84D9A6"
                                                        }
                                                    }
                                                    Text {
                                                        text: {
                                                            if (slotItem.hasBatt) {
                                                                return slotItem.battVal + "%" + (slotItem.ctrl && slotItem.ctrl.charging ? " · Cargando" : "");
                                                            }
                                                            return slotItem.connBadge === "USB" ? "USB · Conectado" : "Conectado";
                                                        }
                                                        color: "#B8B1C4"
                                                        font.pixelSize: 11
                                                    }
                                                }
                                            }

                                            // Botón Identificar compacto dentro de la tarjeta
                                            QamBtn {
                                                Layout.fillWidth: false
                                                Layout.preferredWidth: 96
                                                implicitHeight: 36
                                                actionId: "identify-p" + slotItem.index
                                                compact: true
                                            }
                                        }
                                    }

                                    // Si libre: tarjeta sutil
                                    Rectangle {
                                        visible: !slotItem.isConnected
                                        Layout.fillWidth: true
                                        implicitHeight: 44
                                        radius: 10
                                        color: "#191720"
                                        border.color: "#2E2A38"
                                        border.width: 1

                                        RowLayout {
                                            anchors.fill: parent
                                            anchors.leftMargin: 12
                                            anchors.rightMargin: 12
                                            spacing: 8

                                            Text {
                                                text: "P" + (slotItem.index + 1) + " · Ranura libre"
                                                color: "#9A93A7"
                                                font.pixelSize: 12
                                                font.bold: true
                                            }
                                            Item { Layout.fillWidth: true }
                                            Text {
                                                text: "USB o Bluetooth"
                                                color: "#9A93A7"
                                                font.pixelSize: 11
                                            }
                                        }
                                    }
                                }
                            }

                            ColumnLayout {
                                visible: Array.isArray(root.pepomotePlayers) && root.pepomotePlayers.length > 0
                                Layout.fillWidth: true
                                spacing: 6
                                Layout.topMargin: 4

                                RowLayout {
                                    Layout.fillWidth: true
                                    Text {
                                        text: "Móviles · PepoMote"
                                        color: "#B8B1C4"
                                        font.pixelSize: 11
                                        font.bold: true
                                    }
                                    Item { Layout.fillWidth: true }
                                    Text {
                                        text: root.pepomoteMode.toLowerCase().includes("dolphin") ? "Wii (Dolphin)" : "Mando universal"
                                        color: "#C9A9F0"
                                        font.pixelSize: 10
                                        font.bold: true
                                    }
                                }

                                Repeater {
                                    model: root.pepomotePlayers
                                    delegate: Rectangle {
                                        required property var modelData
                                        required property int index
                                        property bool isNunchuk: modelData && modelData.role === "nunchuk"
                                        property string badgeText: (modelData && modelData.badge) ? String(modelData.badge) : (isNunchuk ? "NC" : ("M" + (index + 1)))
                                        property string roleText: (modelData && modelData.roleLabel) ? String(modelData.roleLabel) : (isNunchuk ? "Nunchuk" : "Móvil PepoMote")
                                        property var battRaw: (modelData && modelData.batteryPct != null) ? modelData.batteryPct : (modelData ? modelData.battery_pct : null)
                                        property var rttRaw: (modelData && modelData.rttMs != null) ? modelData.rttMs : (modelData ? modelData.rtt_ms : null)
                                        Layout.fillWidth: true
                                        implicitHeight: 58
                                        radius: 10
                                        color: isNunchuk ? "#3C252A" : "#1E1C24"
                                        border.color: isNunchuk ? "#E56B7388" : "#2E2A38"
                                        border.width: 1

                                        RowLayout {
                                            anchors.fill: parent
                                            anchors.margins: 9
                                            spacing: 8
                                            Rectangle {
                                                width: 36
                                                height: 28
                                                radius: 14
                                                color: isNunchuk ? "#E56B73" : "#C9A9F0"
                                                Text {
                                                    anchors.centerIn: parent
                                                    text: badgeText
                                                    color: "#1B1722"
                                                    font.pixelSize: 11
                                                    font.bold: true
                                                }
                                            }
                                            ColumnLayout {
                                                Layout.fillWidth: true
                                                spacing: 2
                                                Text {
                                                    text: modelData.name ? String(modelData.name) : "Móvil PepoMote"
                                                    color: "#F2EDE4"
                                                    font.pixelSize: 12
                                                    font.bold: true
                                                    elide: Text.ElideRight
                                                    Layout.fillWidth: true
                                                }
                                                Text {
                                                    text: roleText
                                                    color: isNunchuk ? "#FDE0E3" : "#B8B1C4"
                                                    font.pixelSize: 10
                                                    elide: Text.ElideRight
                                                    Layout.fillWidth: true
                                                }
                                            }
                                            Text {
                                                text: (battRaw == null || Number(battRaw) <= 0 ? "—" : Math.round(Number(battRaw)) + "%") +
                                                      (rttRaw == null ? "" : (" · " + Math.round(Number(rttRaw)) + " ms"))
                                                color: "#B8B1C4"
                                                font.pixelSize: 10
                                            }
                                        }
                                    }
                                }
                            }

                            QamBtn { actionId: "pepomote" }
                        }

                        // ── PESTAÑA 2: MEDIA ──────────────────
                        ColumnLayout {
                            visible: root.activeTab === 2
                            Layout.fillWidth: true
                            spacing: 8

                            Text {
                                text: "Capturas"
                                color: "#B8B1C4"
                                font.pixelSize: 11
                                font.bold: true
                                Layout.leftMargin: 2
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                QamBtn { actionId: "rec-save"; compact: true }
                                QamBtn { actionId: "rec-toggle"; compact: true }
                            }
                            QamBtn { actionId: "rec-replay-toggle"; compact: true }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                QamBtn { actionId: "rec-toggle-desktop"; compact: true }
                                QamBtn { actionId: "rec-toggle-mic"; compact: true }
                            }

                            Text {
                                text: "Chat de voz"
                                color: "#B8B1C4"
                                font.pixelSize: 11
                                font.bold: true
                                Layout.topMargin: 4
                                Layout.leftMargin: 2
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                QamBtn { actionId: "vesktop-mute"; compact: true }
                                QamBtn { actionId: "vesktop-deaf"; compact: true }
                                QamBtn { actionId: root.vesktopInVoice ? "vesktop-disconnect" : "vesktop-focus"; compact: true }
                            }

                            Text {
                                text: root.sfTrack.length > 0 ? ("Música · " + root.sfTrack) : "Música"
                                color: "#B8B1C4"
                                font.pixelSize: 11
                                font.bold: true
                                elide: Text.ElideRight
                                Layout.fillWidth: true
                                Layout.topMargin: 4
                                Layout.leftMargin: 2
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                QamBtn { actionId: "sf-prev"; compact: true }
                                QamBtn { actionId: "sf-toggle"; compact: true }
                                QamBtn { actionId: "sf-next"; compact: true }
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                QamBtn { actionId: "sf-vol-down"; compact: true }
                                QamBtn { actionId: "sf-vol-up"; compact: true }
                            }
                        }

                        // ── PESTAÑA 3: ENERGÍA ─────────────────
                        ColumnLayout {
                            visible: root.activeTab === 3
                            Layout.fillWidth: true
                            spacing: 8

                            QamBtn { actionId: "mode-all" }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                QamBtn { actionId: "suspend"; compact: true }
                                QamBtn { actionId: "reboot"; compact: true }
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                QamBtn { actionId: "poweroff"; compact: true }
                                QamBtn { actionId: "quit"; compact: true }
                            }
                        }
                    }
                }

                // Pie de tarjeta anclado al fondo con instrucciones de navegación
                Text {
                    Layout.fillWidth: true
                    Layout.topMargin: 4
                    text: "Cruceta Navegar · L1/R1 Pestaña · Confirmar · Atrás / F12 Cerrar"
                    color: "#9A93A7"
                    font.pixelSize: 11
                    horizontalAlignment: Text.AlignHCenter
                }
            }
        }
    }

    // ── 2. Toast HUD temporal estilo Nintendo Switch (arriba-izquierda, click-through) ─
    PanelWindow {
        id: toastWindow
        screen: root.targetScreen()
        visible: root.toastVisible
        color: "transparent"
        implicitWidth: 328
        implicitHeight: 68

        anchors {
            top: true
            left: true
        }
        margins {
            top: 16
            left: 16
        }

        WlrLayershell.layer: WlrLayer.Overlay
        WlrLayershell.namespace: "sane-console:toast"
        WlrLayershell.exclusionMode: ExclusionMode.Ignore
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
        mask: Region {}

        Rectangle {
            anchors.left: parent.left
            anchors.top: parent.top
            height: 56
            width: Math.min(320, Math.max(176, toastContent.implicitWidth + 28))
            radius: 14
            color: "#EB151419"
            border.color: root.toastAccent()
            border.width: 1

            RowLayout {
                id: toastContent
                anchors.fill: parent
                anchors.leftMargin: 14
                anchors.rightMargin: 14
                spacing: 10

                Rectangle {
                    width: 10
                    height: 10
                    radius: 5
                    color: root.toastAccent()
                }

                ColumnLayout {
                    spacing: 1
                    Text {
                        text: root.toastTitle
                        color: "#F2EDE4"
                        font.pixelSize: 13
                        font.bold: true
                    }
                    Text {
                        visible: root.toastSub.length > 0
                        text: root.toastSub
                        color: "#B3ACBE"
                        font.pixelSize: 11
                        elide: Text.ElideRight
                        Layout.maximumWidth: 250
                    }
                }
            }
        }
    }
}
