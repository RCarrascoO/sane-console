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
    property int selectedIndex: 0

    // Orden exacto de elementos navegables (vol-down y vol-up comparten fila visual).
    readonly property var items: [
        { id: "resume",        label: "Volver a " + root.gameTitle,                  danger: false, row: 0, col: 0 },
        { id: "sf-toggle",     label: "Spotifast: " + (root.sfPlaying ? "Pausar" : "Reproducir"), danger: false, row: 1, col: 0 },
        { id: "sf-next",       label: "Siguiente canción",                           danger: false, row: 2, col: 0 },
        { id: "sf-vol-down",   label: "Vol −5%",                                     danger: false, row: 3, col: 0 },
        { id: "sf-vol-up",     label: "Vol +5% (" + root.sfVolPct + "%)",            danger: false, row: 3, col: 1 },
        { id: "profile",       label: "Submodo: " + root.profileLabel,               danger: false, row: 4, col: 0 },
        { id: "cursor",        label: "Cursor mando: " + (root.cursorOn ? "ON" : "OFF"), danger: false, row: 5, col: 0 },
        { id: "pepomote",      label: "Abrir PepoMote",                              danger: false, row: 6, col: 0 },
        { id: "close-session", label: "Cerrar juego / app actual",                   danger: true,  row: 7, col: 0 },
        { id: "mode-trabajo",  label: "Cambiar a Trabajo",                           danger: false, row: 8, col: 0 },
        { id: "mode-all",      label: "Cambiar a ALL",                               danger: false, row: 9, col: 0 },
        { id: "reboot",        label: "Reiniciar equipo",                            danger: false, row: 10, col: 0 },
        { id: "poweroff",      label: "Apagar equipo",                               danger: true,  row: 11, col: 0 },
        { id: "quit",          label: "Salir de sane-console",                       danger: false, row: 12, col: 0 }
    ]

    function emitAction(actionId) {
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
        } catch (e) {
            console.log("SANE_QAM_ERR:" + e);
        }
    }

    function findIndexAt(row, col) {
        for (let i = 0; i < root.items.length; i++) {
            if (root.items[i].row === row && root.items[i].col === col) return i;
        }
        for (let i = 0; i < root.items.length; i++) {
            if (root.items[i].row === row) return i;
        }
        return -1;
    }

    function handleNav(action) {
        if (!root.open) return;
        const cur = root.items[root.selectedIndex] || root.items[0];
        if (action === "down") {
            const next = findIndexAt(cur.row + 1, cur.col);
            if (next >= 0) root.selectedIndex = next;
        } else if (action === "up") {
            const prev = findIndexAt(cur.row - 1, cur.col);
            if (prev >= 0) root.selectedIndex = prev;
        } else if (action === "right") {
            if (cur.row === 3 && cur.col === 0) root.selectedIndex = findIndexAt(3, 1);
        } else if (action === "left") {
            if (cur.row === 3 && cur.col === 1) root.selectedIndex = findIndexAt(3, 0);
        } else if (action === "confirm") {
            emitAction(cur.id);
        } else if (action === "back") {
            emitAction("resume");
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
    }

    PanelWindow {
        id: panel
        screen: root.targetScreen()
        visible: root.open
        color: "transparent"
        implicitWidth: 360

        anchors {
            top: true
            bottom: true
            right: true
        }

        WlrLayershell.layer: WlrLayer.Overlay
        WlrLayershell.namespace: "sane-console:qam"
        WlrLayershell.exclusionMode: ExclusionMode.Ignore
        WlrLayershell.keyboardFocus: root.open ? WlrKeyboardFocus.Exclusive : WlrKeyboardFocus.None

        Rectangle {
            id: card
            anchors.fill: parent
            color: "#f50b0f19"
            border.color: "#33ffffff"
            border.width: 1
            focus: root.open

            Keys.onPressed: (event) => {
                if (event.key === Qt.Key_Up) { root.handleNav("up"); event.accepted = true; }
                else if (event.key === Qt.Key_Down) { root.handleNav("down"); event.accepted = true; }
                else if (event.key === Qt.Key_Left) { root.handleNav("left"); event.accepted = true; }
                else if (event.key === Qt.Key_Right) { root.handleNav("right"); event.accepted = true; }
                else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Space) {
                    root.handleNav("confirm"); event.accepted = true;
                } else if (event.key === Qt.Key_Escape || event.key === Qt.Key_F10) {
                    root.handleNav("back"); event.accepted = true;
                }
            }

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 16
                spacing: 6

                // Header
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2
                        Text {
                            text: "EN JUEGO · MENÚ RÁPIDO"
                            color: "#38bdf8"
                            font.pixelSize: 11
                            font.bold: true
                        }
                        Text {
                            Layout.fillWidth: true
                            text: root.gameTitle
                            color: "#f8fafc"
                            font.pixelSize: 18
                            font.bold: true
                            elide: Text.ElideRight
                        }
                    }

                    Rectangle {
                        width: 34; height: 34; radius: 17
                        color: closeArea.containsMouse ? "#33ffffff" : "#1affffff"
                        Text {
                            anchors.centerIn: parent
                            text: "×"
                            color: "#f8fafc"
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

                // Now playing pill
                Rectangle {
                    Layout.fillWidth: true
                    visible: root.sfTrack.length > 0
                    color: "#18ffffff"
                    border.color: "#22ffffff"
                    border.width: 1
                    radius: 10
                    implicitHeight: 34

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 10
                        anchors.rightMargin: 10
                        spacing: 8
                        Rectangle {
                            width: 7; height: 7; radius: 4
                            color: root.sfPlaying ? "#4ade80" : "#94a3b8"
                        }
                        Text {
                            Layout.fillWidth: true
                            text: root.sfTrack
                            color: "#e2e8f0"
                            font.pixelSize: 12
                            elide: Text.ElideRight
                        }
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    height: 1
                    color: "#22ffffff"
                }

                // Items list
                Repeater {
                    model: [
                        [0], [1], [2], [3, 4], [5], [6], [7], [8],
                        [-1], [9], [10],
                        [-1], [11], [12], [13]
                    ]

                    delegate: Item {
                        id: rowWrap
                        required property var modelData
                        Layout.fillWidth: true
                        implicitHeight: modelData[0] === -1 ? 7 : 37

                        Rectangle {
                            visible: rowWrap.modelData[0] === -1
                            anchors.verticalCenter: parent.verticalCenter
                            width: parent.width
                            height: 1
                            color: "#22ffffff"
                        }

                        RowLayout {
                            visible: rowWrap.modelData[0] !== -1
                            anchors.fill: parent
                            spacing: 8

                            Repeater {
                                model: rowWrap.modelData[0] === -1 ? [] : rowWrap.modelData
                                delegate: Rectangle {
                                    required property int modelData
                                    readonly property int idx: modelData
                                    readonly property var item: root.items[idx]
                                    readonly property bool focused: root.selectedIndex === idx

                                    Layout.fillWidth: true
                                    Layout.fillHeight: true
                                    radius: 10
                                    color: focused
                                        ? (item.danger ? "#40ef4444" : "#3338bdf8")
                                        : (ma.containsMouse ? "#20ffffff" : (rowWrap.modelData.length > 1 ? "#14ffffff" : "transparent"))
                                    border.color: focused ? (item.danger ? "#f87171" : "#38bdf8") : (rowWrap.modelData.length > 1 ? "#22ffffff" : "transparent")
                                    border.width: focused ? 2 : 1

                                    Text {
                                        anchors.verticalCenter: parent.verticalCenter
                                        anchors.left: rowWrap.modelData.length > 1 ? undefined : parent.left
                                        anchors.leftMargin: rowWrap.modelData.length > 1 ? 0 : 12
                                        anchors.horizontalCenter: rowWrap.modelData.length > 1 ? parent.horizontalCenter : undefined
                                        text: item.label
                                        color: item.danger ? "#fecaca" : "#f1f5f9"
                                        font.pixelSize: 13
                                        font.bold: true
                                        elide: Text.ElideRight
                                    }

                                    MouseArea {
                                        id: ma
                                        anchors.fill: parent
                                        hoverEnabled: true
                                        onEntered: root.selectedIndex = idx
                                        onClicked: root.emitAction(item.id)
                                    }
                                }
                            }
                        }
                    }
                }

                Item { Layout.fillHeight: true }

                Text {
                    Layout.fillWidth: true
                    text: "PS / Share+Options / ○  Cerrar menú"
                    color: "#94a3b8"
                    font.pixelSize: 11
                    horizontalAlignment: Text.AlignHCenter
                }
            }
        }
    }
}
