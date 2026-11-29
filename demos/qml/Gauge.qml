// ECharts example gauge: one value with its progress arc.
import Ljos.Charts

Demo {
    Tooltip {
        formatter: "{a} <br/>{b} : {c}%"
    }
    GaugeSeries {
        name: "Pressure"
        progress: true
        detailFormatter: "{value}"
        detailAnimates: true
        names: ["SCORE"]
        values: [50]
    }
}
