// Bars lying down, each with the range it was measured over: a whisker from
// low to high across the bar's end, and the label past it. Ljós' own; ECharts
// has no range on a bar.
import Ljos.Charts

Demo {
    Tooltip {
        trigger: "item"
    }
    PlotArea {
        left: "8"
        right: "32"
        containLabel: true
    }
    ValueAxis {}
    CategoryAxis {
        categories: ["dioxus-desktop", "Qt Quick (JIT)", "Iced on the web", "Ljós web (compile)"]
        inverse: true
    }
    BarSeries {
        name: "Start-up"
        values: [182, 240, 96, 131]
        low: [160, 205, 88, 117]
        high: [214, 288, 109, 150]
        labelVisible: true
        labelPosition: "right"
    }
}
