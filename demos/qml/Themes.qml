// A theme from the app's palette: its colours over the light or dark base.
Demo {
    id: demo
    theme: JSON.stringify({
        dark: demo.dark,
        color: demo.dark ? ["#7aa2f7", "#9ece6a", "#e0af68", "#f7768e"]
                         : ["#2f5bd3", "#2e8540", "#b26a00", "#c8324b"],
        backgroundColor: demo.dark ? "#1a1b26" : "#fbfbfd",
        textColor: demo.dark ? "#c0caf5" : "#1f2330"
    })
    option: ({
        title: { text: "Palette" },
        legend: {},
        tooltip: { trigger: "axis" },
        xAxis: { type: "category", data: ["A", "B", "C", "D", "E"] },
        yAxis: {},
        series: [
            { name: "One", type: "bar", data: [5, 20, 36, 10, 10] },
            { name: "Two", type: "bar", data: [15, 10, 26, 20, 5] },
            { name: "Three", type: "line", data: [10, 15, 30, 18, 12] },
            { name: "Four", type: "line", smooth: true, data: [3, 8, 12, 25, 22] }
        ]
    })
}
