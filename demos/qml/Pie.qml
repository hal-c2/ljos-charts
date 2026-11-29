// ECharts example pie-doughnut, with outer labels.
import Ljos.Charts

Demo {
    Legend {
        top: "5"
    }
    Tooltip {
        trigger: "item"
    }
    PieSeries {
        name: "Access from"
        radius: ["40%", "70%"]
        center: ["50%", "55%"]
        borderRadius: 6
        names: ["Search", "Direct", "Email", "Union ads", "Video ads"]
        values: [1048, 735, 580, 484, 300]
    }
}
