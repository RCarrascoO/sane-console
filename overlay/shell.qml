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
    property string primaryOutput: "DVI-D-1"
    property string profileLabel: "PC"
    property bool cursorOn: false
    property bool sfPlaying: false
    property string sfTrack: ""
    property int sfVolPct: 100

    // Estado vivo de sane-rec
    property bool recAvailable: false
    property bool recRunning: false
    property bool recRecording: false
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
    property bool voiceHudEnabled: true
    property bool consoleFocused: true
    property var speakingNames: []
    property var speakingMembers: []

    // Toast estilo Nintendo Switch (arriba-izquierda)
    property bool toastVisible: false
    property string toastTitle: ""
    property string toastSub: ""
    property string toastTone: "saved" // saving | saved | error | recording

    property int selectedIndex: 0

    // Filas deterministas para navegación 2D limpia (wide vs narrow)
    readonly property var wideRows: [
        [0],
        [1, 2, 11, 12],
        [3, 13],
        [4, 5, 6, 14],
        [7, 8, 15],
        [9, 10, 16, 17, 18]
    ]

    readonly property var narrowRows: [
        [0],
        [1, 2],
        [3],
        [4, 5, 6],
        [7, 8],
        [9, 10],
        [11, 12],
        [13],
        [14],
        [15],
        [16, 17, 18]
    ]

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

    function bufferStatusLabel() {
        if (!root.recRunning) return "Búfer clips: DETENIDO";
        return "Búfer: " + root.recBufferSecs + "/" + root.recDurationSecs + " s · " + Math.round(root.recRamMb) + "/" + root.recMaxMemoryMb + " MB";
    }

    function toastAccent() {
        if (root.toastTone === "saved") return "#84D9A6";
        if (root.toastTone === "error" || root.toastTone === "recording") return "#E56B73";
        return "#C9A9F0";
    }

    // Lista dinámica de elementos navegables en el QAM (índices 0..18)
    readonly property var items: [
        { id: "resume",            label: "Volver a " + root.gameTitle,                                                                  tone: "primary" },
        { id: "rec-save",          label: saveClipLabel(),                                                                               tone: "grape" },
        { id: "rec-toggle",        label: root.recRecording ? ("■ Parar " + formatElapsed(root.recElapsedSecs)) : "● Grabar",            tone: root.recRecording ? "danger" : "neutral" },
        { id: "rec-replay-toggle", label: bufferStatusLabel(),                                                                           tone: root.recRunning ? "mint" : "neutral" },
        { id: "vesktop-mute",      label: !root.vesktopConnected ? "Vesktop Mic" : (root.vesktopMute ? "Mic: MUTE" : "Mic: ON"),         tone: (root.vesktopConnected && root.vesktopMute) ? "danger" : "neutral" },
        { id: "vesktop-deaf",      label: !root.vesktopConnected ? "Vesktop Audio" : (root.vesktopDeaf ? "Audio: DEAF" : "Audio: ON"),   tone: (root.vesktopConnected && root.vesktopDeaf) ? "danger" : "neutral" },
        { id: root.vesktopInVoice ? "vesktop-disconnect" : "vesktop-focus", label: root.vesktopInVoice ? "Colgar" : "Vesktop",           tone: root.vesktopInVoice ? "danger" : "neutral" },
        { id: "sf-toggle",         label: root.sfPlaying ? "Pausar" : "Reproducir",                                                      tone: "neutral" },
        { id: "sf-next",           label: "Siguiente",                                                                                   tone: "neutral" },
        { id: "sf-vol-down",       label: "Vol −5%",                                                                                     tone: "neutral" },
        { id: "sf-vol-up",         label: "Vol +5% (" + root.sfVolPct + "%)",                                                            tone: "neutral" },
        { id: "profile",           label: "Submodo: " + root.profileLabel,                                                               tone: "neutral" },
        { id: "voice-hud-toggle",  label: "Overlay voz: " + (root.voiceHudEnabled ? "ON" : "OFF"),                                       tone: "neutral" },
        { id: "cursor",            label: "Cursor mando: " + (root.cursorOn ? "ON" : "OFF"),                                             tone: "neutral" },
        { id: "close-session",     label: "Cerrar juego / app actual",                                                                   tone: "danger" },
        { id: "mode-all",          label: "Cambiar a ALL (Escritorio)",                                                                  tone: "neutral" },
        { id: "reboot",            label: "Reiniciar",                                                                                   tone: "neutral" },
        { id: "poweroff",          label: "Apagar",                                                                                      tone: "danger" },
        { id: "quit",              label: "Salir",                                                                                       tone: "neutral" }
    ]

    function emitAction(actionId) {
        if (actionId !== "resume") console.log("SANE_QAM_SFX:confirm");
        console.log("SANE_QAM_ACTION:" + actionId);
    }

    function applyStateJson(raw) {
        try {
            const s = JSON.parse(raw);
            if (typeof s.gameTitle === "string" && s.gameTitle.length > 0) root.gameTitle = s.gameTitle;
            if (typeof s.primaryOutput === "string" && s.primaryOutput.length > 0) root.primaryOutput = s.primaryOutput;
            if (typeof s.profileLabel === "string") root.profileLabel = s.profileLabel;
            if (typeof s.cursorOn === "boolean") root.cursorOn = s.cursorOn;
            if (typeof s.sfPlaying === "boolean") root.sfPlaying = s.sfPlaying;
            if (typeof s.sfTrack === "string") root.sfTrack = s.sfTrack;
            if (typeof s.sfVolPct === "number") root.sfVolPct = Math.round(s.sfVolPct);
            if (typeof s.recAvailable === "boolean") root.recAvailable = s.recAvailable;
            if (typeof s.recRunning === "boolean") root.recRunning = s.recRunning;
            if (typeof s.recRecording === "boolean") root.recRecording = s.recRecording;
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
            if (typeof s.voiceHudEnabled === "boolean") root.voiceHudEnabled = s.voiceHudEnabled;
            if (typeof s.consoleFocused === "boolean") root.consoleFocused = s.consoleFocused;
            if (Array.isArray(s.speakingNames)) root.speakingNames = s.speakingNames;
            if (Array.isArray(s.speakingMembers)) root.speakingMembers = s.speakingMembers;
        } catch (e) {
            console.log("SANE_QAM_ERR:" + e);
        }
    }

    function activeMatrix() {
        return panel.wide ? root.wideRows : root.narrowRows;
    }

    function handleNav(action) {
        if (!root.open) return;
        const prevIdx = root.selectedIndex;
        const rows = activeMatrix();
        let rIdx = -1;
        let cIdx = -1;
        for (let r = 0; r < rows.length; r++) {
            const c = rows[r].indexOf(root.selectedIndex);
            if (c >= 0) { rIdx = r; cIdx = c; break; }
        }
        if (rIdx < 0) { rIdx = 0; cIdx = 0; }

        if (action === "right") {
            if (cIdx + 1 < rows[rIdx].length) root.selectedIndex = rows[rIdx][cIdx + 1];
        } else if (action === "left") {
            if (cIdx > 0) root.selectedIndex = rows[rIdx][cIdx - 1];
        } else if (action === "down") {
            if (rIdx + 1 < rows.length) {
                const next = rows[rIdx + 1];
                const ratio = rows[rIdx].length > 1 ? cIdx / (rows[rIdx].length - 1) : 0;
                const nc = next.length > 1 ? Math.round(ratio * (next.length - 1)) : 0;
                root.selectedIndex = next[Math.min(next.length - 1, nc)];
            }
        } else if (action === "up") {
            if (rIdx > 0) {
                const prev = rows[rIdx - 1];
                const ratio = rows[rIdx].length > 1 ? cIdx / (rows[rIdx].length - 1) : 0;
                const pc = prev.length > 1 ? Math.round(ratio * (prev.length - 1)) : 0;
                root.selectedIndex = prev[Math.min(prev.length - 1, pc)];
            }
        } else if (action === "confirm") {
            const cur = root.items[root.selectedIndex];
            if (cur) emitAction(cur.id);
        } else if (action === "back") {
            emitAction("resume");
        }

        if (root.selectedIndex !== prevIdx) {
            console.log("SANE_QAM_SFX:move");
        }

        if (!panel.wide && rows.length > 0) {
            const approxY = Math.max(0, rIdx * 48 - 100);
            narrowFlick.contentY = Math.min(approxY, Math.max(0, narrowFlick.contentHeight - narrowFlick.height));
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
            root.selectedIndex = 0;
            root.open = true;
            console.log("SANE_QAM_STATE:OPEN");
        }

        function setState(stateJson: string) {
            root.applyStateJson(stateJson);
        }

        function closePanel() {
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

        function setHud(hudJson: string) {
            root.applyStateJson(hudJson);
        }
    }

    component QamBtn: Rectangle {
        id: btnRoot
        required property int idx
        property bool compact: false
        readonly property var item: root.items[idx]
        readonly property bool focused: root.selectedIndex === idx

        Layout.fillWidth: true
        implicitHeight: compact ? 38 : 42
        radius: 11
        color: {
            if (focused) {
                if (item.tone === "danger") return "#E56B73";
                return "#F2EDE4";
            }
            if (btnMa.containsMouse) return "#272430";
            if (item.tone === "danger") return "#3C1E24";
            if (item.tone === "mint") return "#1B3025";
            if (item.tone === "grape") return "#362250";
            return "#1E1C24";
        }
        border.color: {
            if (focused) return "#6E3EA1";
            if (item.tone === "danger") return "#E56B7366";
            if (item.tone === "mint") return "#84D9A666";
            if (item.tone === "grape") return "#C9A9F055";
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
            text: btnRoot.item.label
            color: {
                if (btnRoot.focused) return "#221730";
                if (btnRoot.item.tone === "danger") return "#FDE0E3";
                if (btnRoot.item.tone === "mint") return "#D5F3E0";
                if (btnRoot.item.tone === "grape") return "#EFE4FA";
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
            onEntered: root.selectedIndex = btnRoot.idx
            onClicked: root.emitAction(btnRoot.item.id)
        }
    }

    // ── 1. Centro de Control flotante adaptable (2 columnas en pantalla ancha) ─
    PanelWindow {
        id: panel
        screen: root.targetScreen()
        visible: root.open
        color: "transparent"
        readonly property bool wide: width >= 760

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

        // Scrim oscuro clickeable para cerrar
        Rectangle {
            anchors.fill: parent
            color: "#A60B0A0F"
            MouseArea {
                anchors.fill: parent
                onClicked: root.emitAction("resume")
            }
        }

        Rectangle {
            id: card
            anchors.centerIn: parent
            width: panel.wide ? Math.min(parent.width - 48, 780) : Math.min(parent.width - 24, 420)
            height: Math.min(parent.height - 32, cardBody.implicitHeight + 36)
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
                else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Space) {
                    root.handleNav("confirm"); event.accepted = true;
                } else if (event.key === Qt.Key_Escape || event.key === Qt.Key_F12) {
                    root.handleNav("back"); event.accepted = true;
                }
            }

            // Absorbe clics dentro de la tarjeta
            MouseArea { anchors.fill: parent }

            Flickable {
                id: narrowFlick
                anchors.fill: parent
                anchors.margins: 18
                contentWidth: width
                contentHeight: cardBody.implicitHeight
                interactive: contentHeight > height
                clip: true

                ColumnLayout {
                    id: cardBody
                    width: narrowFlick.width
                    spacing: 12

                    // Cabecera
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            Text {
                                Layout.fillWidth: true
                                text: root.gameTitle
                                color: "#F2EDE4"
                                font.pixelSize: 20
                                font.bold: true
                                elide: Text.ElideRight
                            }
                            RowLayout {
                                spacing: 6
                                Rectangle {
                                    color: "#272430"
                                    border.color: "#2E2A38"
                                    border.width: 1
                                    radius: 999
                                    implicitHeight: 20
                                    implicitWidth: profTxt.implicitWidth + 14
                                    Text {
                                        id: profTxt
                                        anchors.centerIn: parent
                                        text: root.profileLabel
                                        color: "#C9A9F0"
                                        font.pixelSize: 10
                                        font.bold: true
                                    }
                                }
                                Rectangle {
                                    visible: root.vesktopInVoice && root.vesktopChannel.length > 0
                                    color: "#1B3025"
                                    border.color: "#84D9A666"
                                    border.width: 1
                                    radius: 999
                                    implicitHeight: 20
                                    implicitWidth: Math.min(220, voxTxt.implicitWidth + 14)
                                    Text {
                                        id: voxTxt
                                        anchors.centerIn: parent
                                        text: "En voz · " + root.vesktopChannel
                                        color: "#D5F3E0"
                                        font.pixelSize: 10
                                        font.bold: true
                                        elide: Text.ElideRight
                                        width: Math.min(196, implicitWidth)
                                    }
                                }
                                Rectangle {
                                    visible: root.recRunning
                                    color: "#1E1C24"
                                    border.color: "#2E2A38"
                                    border.width: 1
                                    radius: 999
                                    implicitHeight: 20
                                    implicitWidth: bufPillTxt.implicitWidth + 14
                                    Text {
                                        id: bufPillTxt
                                        anchors.centerIn: parent
                                        text: "Búfer " + root.recBufferSecs + "/" + root.recDurationSecs + " s"
                                        color: "#B3ACBE"
                                        font.pixelSize: 10
                                        font.bold: true
                                    }
                                }
                            }
                        }

                        Rectangle {
                            width: 34; height: 34; radius: 17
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

                    // Fila 0: Volver al juego (ancho completo)
                    QamBtn { idx: 0 }

                    // Cuerpo: 2 columnas en pantalla ancha, 1 columna apilada en pantalla estrecha
                    GridLayout {
                        Layout.fillWidth: true
                        columns: panel.wide ? 2 : 1
                        columnSpacing: 16
                        rowSpacing: 10

                        // Columna izquierda: Media & Social
                        ColumnLayout {
                            Layout.fillWidth: true
                            Layout.alignment: Qt.AlignTop
                            spacing: 6

                            Text {
                                text: "Capturas · sane-rec"
                                color: "#B3ACBE"
                                font.pixelSize: 11
                                font.bold: true
                                Layout.leftMargin: 4
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                QamBtn { idx: 1; compact: true }
                                QamBtn { idx: 2; compact: true }
                            }
                            QamBtn { idx: 3; compact: true }

                            Text {
                                text: "Voz · Vesktop"
                                color: "#B3ACBE"
                                font.pixelSize: 11
                                font.bold: true
                                Layout.topMargin: 4
                                Layout.leftMargin: 4
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                QamBtn { idx: 4; compact: true }
                                QamBtn { idx: 5; compact: true }
                                QamBtn { idx: 6; compact: true }
                            }

                            Text {
                                text: root.sfTrack.length > 0 ? ("Música · " + root.sfTrack) : "Música · Spotifast"
                                color: "#B3ACBE"
                                font.pixelSize: 11
                                font.bold: true
                                elide: Text.ElideRight
                                Layout.fillWidth: true
                                Layout.topMargin: 4
                                Layout.leftMargin: 4
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                QamBtn { idx: 7; compact: true }
                                QamBtn { idx: 8; compact: true }
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                QamBtn { idx: 9; compact: true }
                                QamBtn { idx: 10; compact: true }
                            }
                        }

                        // Columna derecha: Sesión, Consola & Energía
                        ColumnLayout {
                            Layout.fillWidth: true
                            Layout.alignment: Qt.AlignTop
                            spacing: 6

                            Text {
                                text: "Sesión y pantalla"
                                color: "#B3ACBE"
                                font.pixelSize: 11
                                font.bold: true
                                Layout.leftMargin: 4
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                QamBtn { idx: 11; compact: true }
                                QamBtn { idx: 12; compact: true }
                            }
                            QamBtn { idx: 13; compact: true }
                            QamBtn { idx: 14; compact: true }

                            Text {
                                text: "Sistema y energía"
                                color: "#B3ACBE"
                                font.pixelSize: 11
                                font.bold: true
                                Layout.topMargin: 4
                                Layout.leftMargin: 4
                            }
                            QamBtn { idx: 15; compact: true }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                QamBtn { idx: 16; compact: true }
                                QamBtn { idx: 17; compact: true }
                                QamBtn { idx: 18; compact: true }
                            }
                        }
                    }

                    Text {
                        Layout.fillWidth: true
                        text: "Cruceta Navegar · Confirmar · Atrás / F12 Cerrar · Share+L1 Clip"
                        color: "#7D7689"
                        font.pixelSize: 11
                        horizontalAlignment: Text.AlignHCenter
                    }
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

    // ── 3. HUD superior derecho en juego (REC + Hablantes Vesktop, click-through) ──
    PanelWindow {
        id: voiceHudWindow
        screen: root.targetScreen()
        readonly property var entries: root.speakingMembers.length > 0
            ? root.speakingMembers.slice(0, 5)
            : root.speakingNames.slice(0, 5).map((n) => ({ name: String(n), avatarUrl: "" }))
        readonly property bool showRec: root.recRecording && !root.consoleFocused && !root.open
        readonly property bool showVoice: root.voiceHudEnabled && root.vesktopInVoice && entries.length > 0 && !root.open && !root.consoleFocused
        visible: showRec || showVoice
        color: "transparent"
        implicitWidth: 240
        implicitHeight: Math.max(44, (showRec ? 38 : 0) + (showVoice ? entries.length * 38 : 0) + 18)

        anchors {
            top: true
            right: true
        }
        margins {
            top: 16
            right: 16
        }

        WlrLayershell.layer: WlrLayer.Overlay
        WlrLayershell.namespace: "sane-console:voice-hud"
        WlrLayershell.exclusionMode: ExclusionMode.Ignore
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
        mask: Region {}

        ColumnLayout {
            anchors.right: parent.right
            anchors.top: parent.top
            spacing: 6

            Rectangle {
                visible: voiceHudWindow.showRec
                Layout.alignment: Qt.AlignRight
                implicitHeight: 30
                implicitWidth: recRow.implicitWidth + 20
                radius: 15
                color: "#EB3C1E24"
                border.color: "#E56B73AA"
                border.width: 1

                RowLayout {
                    id: recRow
                    anchors.centerIn: parent
                    spacing: 7
                    Rectangle {
                        width: 8
                        height: 8
                        radius: 4
                        color: "#E56B73"
                    }
                    Text {
                        text: "REC · " + root.formatElapsed(root.recElapsedSecs)
                        color: "#FDE0E3"
                        font.pixelSize: 12
                        font.bold: true
                    }
                }
            }

            Repeater {
                model: voiceHudWindow.showVoice ? voiceHudWindow.entries : []
                delegate: Rectangle {
                    id: spkPill
                    required property var modelData
                    readonly property string mName: String(modelData.name || modelData || "")
                    readonly property string mAvatar: String(modelData.avatarUrl || "")
                    Layout.alignment: Qt.AlignRight
                    implicitHeight: 32
                    implicitWidth: Math.min(230, Math.max(96, spkRow.implicitWidth + 18))
                    radius: 16
                    color: "#E6151419"
                    border.color: "#84D9A6AA"
                    border.width: 1

                    RowLayout {
                        id: spkRow
                        anchors.centerIn: parent
                        spacing: 8

                        Rectangle {
                            width: 22
                            height: 22
                            radius: 6
                            color: "#1B3025"
                            border.color: "#84D9A6"
                            border.width: 1

                            Image {
                                id: spkImg
                                anchors.fill: parent
                                anchors.margins: 1
                                source: spkPill.mAvatar
                                visible: spkPill.mAvatar.length > 0 && status === Image.Ready
                                fillMode: Image.PreserveAspectCrop
                                asynchronous: true
                            }

                            Text {
                                anchors.centerIn: parent
                                visible: !spkImg.visible
                                text: spkPill.mName.slice(0, 1).toUpperCase()
                                color: "#D5F3E0"
                                font.pixelSize: 11
                                font.bold: true
                            }
                        }

                        Text {
                            text: spkPill.mName
                            color: "#F2EDE4"
                            font.pixelSize: 12
                            font.bold: true
                            elide: Text.ElideRight
                            Layout.maximumWidth: 165
                        }
                    }
                }
            }
        }
    }
}
