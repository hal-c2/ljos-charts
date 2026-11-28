// One chart filling the window, following the app's palette and the
// person's motion preference. Each demo is this with its own option.
import QtQuick
import Ljos.Charts

Rectangle {
    id: root
    width: 640
    height: 400

    /// The ECharts option, as an object.
    property var option: ({})
    property bool dark: Qt.styleHints.colorScheme === Qt.ColorScheme.Dark
    property bool reducedMotion: Qt.styleHints.accessibility.motionPreference
                                 === Qt.MotionPreference.ReducedMotion
    property string theme: ""
    /// The last event the chart told of, as JSON text.
    property string lastEvent: ""
    /// Every event the chart told of, one JSON text per line.
    property string eventLog: ""
    property alias chart: chart
    /// Where a pointer rests from the start, for a picture of the hover:
    /// negative is nowhere.
    property real probeX: -1
    property real probeY: -1

    Component.onCompleted: if (probeX >= 0) chart.hover(probeX, probeY)

    color: dark ? "#100c2a" : "#ffffff"

    Chart {
        id: chart
        objectName: "chart"
        anchors.fill: parent
        option: JSON.stringify(root.option)
        theme: root.theme
        dark: root.dark
        reducedMotion: root.reducedMotion
        onChartEvent: (json) => {
            root.lastEvent = json
            root.eventLog += json + "\n"
        }
        onAnimate: morphing.restart()

        NumberAnimation on reveal {
            from: 0
            to: 1
            duration: 1000
            easing.type: Easing.InOutCubic
        }

        NumberAnimation {
            id: morphing
            target: chart
            property: "morph"
            from: 0
            to: 1
            duration: 500
            easing.type: Easing.InOutCubic
        }

        HoverHandler {
            onPointChanged: chart.hover(point.position.x, point.position.y)
            onHoveredChanged: if (!hovered) chart.leave()
        }
    }
}
