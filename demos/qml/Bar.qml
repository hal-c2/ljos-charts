// ECharts example bar-simple, two series side by side, labels on top.
Demo {
    option: ({
        tooltip: { trigger: "axis", axisPointer: { type: "shadow" } },
        legend: {},
        xAxis: { type: "category", data: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] },
        yAxis: { type: "value" },
        series: [
            { name: "Direct", type: "bar", data: [120, 200, 150, 80, 70, 110, 130], label: { show: true, position: "top" } },
            { name: "Email", type: "bar", data: [60, 90, 120, 100, 40, 70, 50], itemStyle: { borderRadius: [4, 4, 0, 0] } }
        ]
    })
}
