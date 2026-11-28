// A long series with an inside zoom and a slider under the grid.
Demo {
    option: ({
        tooltip: { trigger: "axis" },
        xAxis: { type: "category", boundaryGap: false, data: Array.from({ length: 200 }, (_, i) => "D" + (i + 1)) },
        yAxis: { type: "value" },
        dataZoom: [{ type: "inside", start: 20, end: 60 }, { type: "slider", start: 20, end: 60 }],
        series: [{
            name: "Signal",
            type: "line",
            showSymbol: false,
            areaStyle: {},
            data: Array.from({ length: 200 }, (_, i) => Math.round(200 + 80 * Math.sin(i / 9) + 40 * Math.sin(i / 3.7)))
        }]
    })
}
