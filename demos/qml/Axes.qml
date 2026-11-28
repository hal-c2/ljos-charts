// Two value axes on either side of one category axis, each named.
Demo {
    option: ({
        tooltip: { trigger: "axis" },
        legend: {},
        grid: { left: 60, right: 60 },
        xAxis: { type: "category", data: ["Jan", "Feb", "Mar", "Apr", "May", "Jun"] },
        yAxis: [
            { type: "value", name: "Rain (ml)" },
            { type: "value", name: "Temp (°C)", position: "right", splitLine: { show: false } }
        ],
        series: [
            { name: "Rain", type: "bar", data: [2.6, 5.9, 9.0, 26.4, 28.7, 70.7] },
            { name: "Temperature", type: "line", yAxisIndex: 1, data: [2.0, 2.2, 3.3, 4.5, 6.3, 10.2] }
        ]
    })
}
