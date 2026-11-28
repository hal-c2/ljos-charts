// A boxplot of five already-summarised samples: min, Q1, median, Q3, max.
Demo {
    option: ({
        tooltip: { trigger: "item" },
        xAxis: { type: "category", data: ["A", "B", "C", "D", "E"] },
        yAxis: { type: "value" },
        series: [{
            name: "boxplot",
            type: "boxplot",
            data: [
                [655, 850, 940, 980, 1175],
                [672.5, 800, 845, 885, 1012.5],
                [780, 840, 855, 880, 940],
                [621.25, 767.5, 815, 865, 1011.25],
                [713.75, 807.5, 810, 870, 963.75]
            ]
        }]
    })
}
