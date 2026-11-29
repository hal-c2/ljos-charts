// ECharts example funnel: five stages, widest first.
import Ljos.Charts

Demo {
    Legend {
        top: "5"
    }
    Tooltip {
        trigger: "item"
        formatter: "{a} <br/>{b} : {c}%"
    }
    FunnelSeries {
        name: "Funnel"
        labelVisible: true
        labelPosition: "inside"
        min: 0
        max: 100
        sort: "descending"
        gap: 2
        left: "10%"
        top: "60"
        bottom: "60"
        width: "80%"
        names: ["Visit", "Inquiry", "Order", "Click", "Show"]
        values: [60, 40, 20, 80, 100]
    }
}
