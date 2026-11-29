// One benchmark workload, as the abtsoftware JavaScript chart performance
// suite defines it (its parameters, reimplemented; the suite's own code is
// GPL-2.0 and is not copied): `lines` (m series of n points, the y axis
// widened every frame), `scatter` (n points moving by up to half a unit
// every frame) and `append` (a line of n points that grows by `inc` every
// frame). Animation is off, as in the suite. The numbers are made in Rust
// (`Workload`, into a `ChartData`), so that no frame's numbers pass
// through script.
//
// Natively a FrameAnimation drives it and the scene logs one `BENCH {…}`
// line when it has run `duration` ms, then quits. On the web the page's own
// requestAnimationFrame calls `step()` instead, so that it is timed exactly
// as ECharts is (web/bench.js).
import QtQuick
import Ljos.Charts

Rectangle {
    id: root
    width: 800
    height: 600
    color: "#ffffff"

    property string test: "lines"
    property int n: 1000
    property int m: 1
    property int inc: 100
    property int duration: 3000
    /// Natively the scene drives itself; the web page drives it.
    property bool selfDriven: true
    property alias chart: chart

    property real yMin: -300
    property real yMax: 300
    property real delta: 0
    property real startedAt: 0
    property var frames: []

    function setUp() {
        if (test === "lines") {
            work.walks(columns, m, n)
            delta = Math.max(Math.abs(yMin), Math.abs(yMax)) / 300
        } else if (test === "scatter") {
            work.scatter(columns, n)
        } else {
            work.walks(columns, 1, n)
        }
    }

    /// One frame's change; the number of points the chart now shows.
    function step() {
        if (test === "lines") {
            // Only the axis changes: the lines are not handed over again.
            yMin -= delta
            yMax += delta
            return n * m
        }
        if (test === "scatter") {
            work.jitter(columns)
            return columns.count
        }
        // Only the new rows go to the chart; it keeps the ones it has.
        work.walkOn(columns, inc)
        return columns.count
    }

    Component.onCompleted: {
        startedAt = Date.now()
        setUp()
        console.log("BENCH-READY " + JSON.stringify({ at: Date.now(), setUpMs: Date.now() - startedAt }))
    }

    Chart {
        id: chart
        anchors.fill: parent

        PlotArea {
            left: "50"
            right: "50"
            top: "20"
            bottom: "50"
        }
        ValueAxis {
            dimension: "x"
            min: root.test === "lines" ? 0 : root.test === "scatter" ? -10 : undefined
            max: root.test === "lines" ? root.n : root.test === "scatter" ? 110 : undefined
        }
        ValueAxis {
            dimension: "y"
            min: root.test === "lines" ? root.yMin : root.test === "scatter" ? -10 : undefined
            max: root.test === "lines" ? root.yMax : root.test === "scatter" ? 60 : undefined
            scale: root.test === "append"
        }
        ChartData {
            id: columns
        }
        Workload {
            id: work
            seed: 7
        }
        Instantiator {
            model: root.test === "lines" ? root.m : 0
            LineSeries {
                source: columns
                xRole: "x"
                valueRole: "y" + index
                symbol: "none"
                lineWidth: 2
                lineColor: "hsl(" + ((index * 360 / root.m) % 360) + ", 70%, 50%)"
                large: true
                largeThreshold: 100
                animation: false
            }
        }
        // Each workload's own series, and none of the others'.
        Instantiator {
            model: root.test === "scatter" ? 1 : 0
            ScatterSeries {
                source: columns
                xRole: "x"
                valueRole: "y"
                symbolSize: 5
                color: "#00FF00"
                large: true
                largeThreshold: 100
                animation: false
            }
        }
        Instantiator {
            model: root.test === "append" ? 1 : 0
            LineSeries {
                source: columns
                xRole: "x"
                valueRole: "y0"
                symbol: "none"
                large: true
                largeThreshold: 100
                animation: false
            }
        }
    }

    FrameAnimation {
        running: root.selfDriven
        property real last: 0
        property int points: 0
        onTriggered: {
            const now = Date.now()
            if (last === 0) {
                console.log("BENCH-FIRST " + JSON.stringify({ at: now }))
            } else {
                root.frames.push(now - last)
            }
            last = now
            points = root.step()
            if (now - root.startedAt >= root.duration) {
                running = false
                console.log("BENCH " + JSON.stringify({ frames: root.frames, points: points }))
                Qt.quit()
            }
        }
    }
}
