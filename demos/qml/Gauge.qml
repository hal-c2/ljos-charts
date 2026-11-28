// ECharts example gauge: one value with its progress arc.
Demo {
    option: ({
        tooltip: { formatter: "{a} <br/>{b} : {c}%" },
        series: [{
            name: "Pressure",
            type: "gauge",
            progress: { show: true },
            detail: { valueAnimation: true, formatter: "{value}" },
            data: [{ value: 50, name: "SCORE" }]
        }]
    })
}
