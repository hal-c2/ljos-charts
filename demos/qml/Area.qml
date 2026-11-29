// ECharts example area-stack: stacked areas, one per series.
import Ljos.Charts

Demo {
    Legend {
        top: "5"
    }
    Tooltip {
        trigger: "axis"
    }
    PlotArea {
        left: "50"
        top: "40"
        right: "30"
        bottom: "30"
    }
    CategoryAxis {
        categories: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
        boundaryGap: false
    }
    ValueAxis {}
    LineSeries {
        name: "Email"
        stack: "Total"
        values: [120, 132, 101, 134, 90, 230, 210]
        area: true
    }
    LineSeries {
        name: "Union Ads"
        stack: "Total"
        values: [220, 182, 191, 234, 290, 330, 310]
        area: true
    }
    LineSeries {
        name: "Video Ads"
        stack: "Total"
        values: [150, 232, 201, 154, 190, 330, 410]
        area: true
    }
}
