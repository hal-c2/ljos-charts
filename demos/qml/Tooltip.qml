// An item tooltip with a formatter template over a bar series.
import Ljos.Charts

Demo {
    Tooltip {
        trigger: "item"
        formatter: "{b}: {c} units"
    }
    CategoryAxis {
        categories: ["North", "East", "South", "West"]
    }
    ValueAxis {}
    BarSeries {
        name: "Sales"
        values: [320, 410, 280, 390]
    }
}
