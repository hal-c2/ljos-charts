// ECharts example funnel: five stages, widest first.
Demo {
    option: ({
        tooltip: { trigger: "item", formatter: "{a} <br/>{b} : {c}%" },
        legend: { top: 5 },
        series: [{
            name: "Funnel",
            type: "funnel",
            left: "10%",
            top: 60,
            bottom: 60,
            width: "80%",
            min: 0,
            max: 100,
            sort: "descending",
            gap: 2,
            label: { show: true, position: "inside" },
            data: [
                { value: 60, name: "Visit" },
                { value: 40, name: "Inquiry" },
                { value: 20, name: "Order" },
                { value: 80, name: "Click" },
                { value: 100, name: "Show" }
            ]
        }]
    })
}
