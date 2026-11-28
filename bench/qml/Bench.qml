// One benchmark workload, as the abtsoftware JavaScript chart performance
// suite defines it (its parameters, reimplemented; the suite's own code is
// GPL-2.0 and is not copied): `lines` (m series of n points, the y axis
// widened every frame), `scatter` (n points moving by up to half a unit
// every frame) and `append` (a line of n points that grows by `inc` every
// frame). Animation is off, as in the suite.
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

    property var xs: []
    property var ys: []
    property real yMin: -300
    property real yMax: 300
    property real delta: 0
    property real startedAt: 0
    property var frames: []

    function walk(count, from, start) {
        const x = [], y = []
        let prev = from
        for (let i = 0; i < count; i++) {
            prev += Math.random() * 10 - 5
            x.push(start + i)
            y.push(prev)
        }
        return { x: x, y: y }
    }

    function pairs(x, y) {
        const out = new Array(x.length)
        for (let i = 0; i < x.length; i++) out[i] = [x[i], y[i]]
        return out
    }

    function setUp() {
        if (test === "lines") {
            const series = []
            for (let s = 0; s < m; s++) {
                const w = walk(n, 0, 0)
                series.push({
                    type: "line", data: pairs(w.x, w.y), symbol: "none",
                    lineStyle: { width: 2, color: "hsl(" + ((s * 360 / m) % 360) + ", 70%, 50%)" },
                    large: true, largeThreshold: 100
                })
            }
            chart.setOption(JSON.stringify({
                animation: false,
                grid: { left: 50, right: 50, top: 20, bottom: 50 },
                xAxis: { type: "value", min: 0, max: n },
                yAxis: { type: "value", min: -300, max: 300 },
                series: series
            }), true)
            delta = Math.max(Math.abs(yMin), Math.abs(yMax)) / 300
        } else if (test === "scatter") {
            for (let i = 0; i < n; i++) {
                xs.push(Math.round(Math.random() * 100))
                ys.push(Math.round(Math.random() * 50))
            }
            chart.setOption(JSON.stringify({
                animation: false,
                grid: { left: 50, right: 50, top: 20, bottom: 50 },
                xAxis: { type: "value", min: -10, max: 110 },
                yAxis: { type: "value", min: -10, max: 60 },
                series: [{ type: "scatter", data: pairs(xs, ys), symbolSize: 5,
                           itemStyle: { color: "#00FF00" }, large: true, largeThreshold: 100 }]
            }), true)
        } else {
            const w = walk(n, 0, 0)
            xs = w.x
            ys = w.y
            chart.setOption(JSON.stringify({
                animation: false,
                grid: { left: 50, right: 50, top: 20, bottom: 50 },
                xAxis: { type: "value" },
                yAxis: { type: "value", scale: true },
                series: [{ type: "line", data: pairs(xs, ys), symbol: "none",
                           large: true, largeThreshold: 100 }]
            }), true)
        }
    }

    /// One frame's change; the number of points the chart now shows.
    function step() {
        if (test === "lines") {
            yMin -= delta
            yMax += delta
            chart.setOption(JSON.stringify({ yAxis: { min: yMin, max: yMax } }), false)
            return n * m
        }
        if (test === "scatter") {
            for (let i = 0; i < xs.length; i++) {
                xs[i] += Math.random() - 0.5
                ys[i] += Math.random() - 0.5
            }
            chart.setOption(JSON.stringify({ series: [{ data: pairs(xs, ys) }] }), false)
            return xs.length
        }
        const w = walk(inc, ys[ys.length - 1], xs.length)
        for (let i = 0; i < inc; i++) {
            xs.push(w.x[i])
            ys.push(w.y[i])
        }
        chart.setOption(JSON.stringify({ series: [{ data: pairs(xs, ys) }] }), false)
        return xs.length
    }

    Component.onCompleted: {
        startedAt = Date.now()
        setUp()
        console.log("BENCH-READY " + JSON.stringify({ at: Date.now(), setUpMs: Date.now() - startedAt }))
    }

    Chart {
        id: chart
        anchors.fill: parent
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
