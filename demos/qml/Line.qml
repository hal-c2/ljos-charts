// ECharts example line-smooth, with a second, stepped series.
import Ljos.Charts

Demo {
    /// The first series, for the scenarios to change.
    property alias visits: visits

    Title {
        text: "Weekly visits"
    }
    Legend {}
    Tooltip {
        trigger: "axis"
    }
    CategoryAxis {
        categories: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
    }
    ValueAxis {}
    LineSeries {
        id: visits
        name: "Visits"
        smooth: true
        values: [820, 932, 901, 934, 1290, 1330, 1320]
    }
    LineSeries {
        name: "Sign-ups"
        step: "middle"
        values: [320, 332, 301, 334, 590, 630, 720]
    }
}
