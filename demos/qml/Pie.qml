// ECharts example pie-doughnut, with outer labels.
Demo {
    option: ({
        tooltip: { trigger: "item" },
        legend: { top: 5 },
        series: [{
            name: "Access from",
            type: "pie",
            radius: ["40%", "70%"],
            center: ["50%", "55%"],
            itemStyle: { borderRadius: 6 },
            data: [
                { value: 1048, name: "Search" },
                { value: 735, name: "Direct" },
                { value: 580, name: "Email" },
                { value: 484, name: "Union ads" },
                { value: 300, name: "Video ads" }
            ]
        }]
    })
}
