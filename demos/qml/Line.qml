// ECharts example line-smooth, with a second, stepped series.
Demo {
    option: ({
        title: { text: "Weekly visits" },
        tooltip: { trigger: "axis" },
        legend: {},
        xAxis: { type: "category", data: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] },
        yAxis: { type: "value" },
        series: [
            { name: "Visits", type: "line", smooth: true, data: [820, 932, 901, 934, 1290, 1330, 1320] },
            { name: "Sign-ups", type: "line", step: "middle", data: [320, 332, 301, 334, 590, 630, 720] }
        ]
    })
}
