// Many series and a legend that wraps; one starts hidden.
Demo {
    option: ({
        legend: { selected: { "Gamma": false } },
        xAxis: { type: "category", data: ["Q1", "Q2", "Q3", "Q4"] },
        yAxis: { type: "value" },
        series: ["Alpha", "Beta", "Gamma", "Delta", "Epsilon", "Zeta", "Eta", "Theta"].map((name, i) => ({
            name: name,
            type: i % 2 ? "bar" : "line",
            data: [1, 2, 3, 4].map(q => (i + 1) * 10 + q * (i % 3 + 2))
        }))
    })
}
