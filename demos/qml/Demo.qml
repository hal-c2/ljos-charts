// One chart filling the window, following the app's palette and the
// person's motion preference. Each demo is this with its own series, axes
// and components declared in it.
import QtQuick
import Ljos.Charts

Rectangle {
    id: root
    width: 640
    height: 400

    /// The chart's series, axes and components, as each demo declares them.
    default property alias elements: chart.resources
    property bool dark: Qt.styleHints.colorScheme === Qt.ColorScheme.Dark
    property bool reducedMotion: Qt.styleHints.accessibility.motionPreference
                                 === Qt.MotionPreference.ReducedMotion
    property alias theme: chart.theme
    property alias palette: chart.palette
    property alias backgroundColor: chart.backgroundColor
    property alias textColor: chart.textColor
    property alias fontFamily: chart.fontFamily
    property alias fontSize: chart.fontSize
    property alias chart: chart
    /// Everything the chart told, in order: `type` is the signal's name.
    property alias events: told
    /// Where a pointer rests from the start, for a picture of the hover:
    /// negative is nowhere.
    property real probeX: -1
    property real probeY: -1

    /// Keeps what a signal told, every row with the same roles.
    function tell(type, e) {
        told.append({
            type: type,
            seriesIndex: e.seriesIndex ?? -1,
            dataIndex: e.dataIndex ?? -1,
            seriesName: e.seriesName ?? "",
            name: e.name ?? "",
            value: e.value ?? NaN,
            shown: e.shown ?? false,
            index: e.index ?? -1,
            start: e.start ?? NaN,
            end: e.end ?? NaN,
            action: e.action ?? "",
            path: (e.path ?? []).join("/")
        })
    }

    Component.onCompleted: if (probeX >= 0) chart.hover(probeX, probeY)

    color: dark ? "#100c2a" : "#ffffff"

    ListModel {
        id: told
    }

    Chart {
        id: chart
        objectName: "chart"
        anchors.fill: parent
        activeFocusOnTab: true
        dark: root.dark
        reducedMotion: root.reducedMotion
        onClicked: (seriesIndex, dataIndex, seriesName, name, value) =>
            root.tell("clicked", { seriesIndex, dataIndex, seriesName, name, value })
        onHovered: (seriesIndex, dataIndex, seriesName, name, value) =>
            root.tell("hovered", { seriesIndex, dataIndex, seriesName, name, value })
        onUnhovered: (seriesIndex, dataIndex, seriesName, name, value) =>
            root.tell("unhovered", { seriesIndex, dataIndex, seriesName, name, value })
        onLegendToggled: (name, shown) => root.tell("legendToggled", { name, shown })
        onLegendScrolled: index => root.tell("legendScrolled", { index })
        onZoomed: (index, start, end) => root.tell("zoomed", { index, start, end })
        onNavigated: (seriesIndex, action, path) => root.tell("navigated", { seriesIndex, action, path })
        onRangeSelected: (index, selected) => root.tell("rangeSelected", { index, path: selected })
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
