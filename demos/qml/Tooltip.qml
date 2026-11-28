// An item tooltip with a formatter template over a bar series.
Demo {
    option: ({
        tooltip: { trigger: "item", formatter: "{b}: {c} units" },
        xAxis: { type: "category", data: ["North", "East", "South", "West"] },
        yAxis: { type: "value" },
        series: [{ name: "Sales", type: "bar", data: [320, 410, 280, 390] }]
    })
}
