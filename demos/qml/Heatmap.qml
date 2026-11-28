// ECharts example heatmap-cartesian, cut to three days: each cell is
// [hour, day, value], coloured by a continuous visualMap.
Demo {
    option: ({
        tooltip: { trigger: "item" },
        grid: { left: 60, right: 30, top: 20, bottom: 90 },
        xAxis: { type: "category", splitArea: { show: true },
                 data: ["12a", "2a", "4a", "6a", "8a", "10a", "12p", "2p", "4p", "6p", "8p", "10p"] },
        yAxis: { type: "category", splitArea: { show: true },
                 data: ["Saturday", "Friday", "Thursday"] },
        visualMap: { min: 0, max: 10, calculable: true, orient: "horizontal",
                     left: "center", bottom: 10 },
        series: [{
            name: "Punch Card",
            type: "heatmap",
            label: { show: true },
            data: [
                [0, 0, 5], [1, 0, 1], [2, 0, 0], [3, 0, 0], [4, 0, 0], [5, 0, 2],
                [6, 0, 3], [7, 0, 7], [8, 0, 6], [9, 0, 4], [10, 0, 2], [11, 0, 1],
                [0, 1, 7], [1, 1, 0], [2, 1, 0], [3, 1, 1], [4, 1, 3], [5, 1, 4],
                [6, 1, 6], [7, 1, 9], [8, 1, 10], [9, 1, 8], [10, 1, 5], [11, 1, 2],
                [0, 2, 1], [1, 2, 1], [2, 2, 0], [3, 2, 0], [4, 2, 2], [5, 2, 5],
                [6, 2, 8], [7, 2, 6], [8, 2, 4], [9, 2, 3], [10, 2, 3], [11, 2, 0]
            ]
        }]
    })
}
