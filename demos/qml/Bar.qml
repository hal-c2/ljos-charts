// ECharts example bar-simple, two series side by side, labels on top.
import Ljos.Charts

Demo {
    /// The first series, for the scenarios to change.
    property alias direct: direct

    Legend {}
    Tooltip {
        trigger: "axis"
        pointer: "shadow"
    }
    CategoryAxis {
        categories: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
    }
    ValueAxis {}
    BarSeries {
        id: direct
        name: "Direct"
        labelVisible: true
        labelPosition: "top"
        values: [120, 200, 150, 80, 70, 110, 130]
    }
    BarSeries {
        name: "Email"
        cornerRadii: [4, 4, 0, 0]
        values: [60, 90, 120, 100, 40, 70, 50]
    }
}
