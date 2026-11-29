// Two value axes on either side of one category axis, each named.
import Ljos.Charts

Demo {
    Legend {}
    Tooltip {
        trigger: "axis"
    }
    PlotArea {
        left: "60"
        right: "60"
    }
    CategoryAxis {
        categories: ["Jan", "Feb", "Mar", "Apr", "May", "Jun"]
    }
    ValueAxis {
        name: "Rain (ml)"
    }
    ValueAxis {
        id: yAxis1
        name: "Temp (°C)"
        position: "right"
        splitLines: false
    }
    BarSeries {
        name: "Rain"
        values: [2.6, 5.9, 9, 26.4, 28.7, 70.7]
    }
    LineSeries {
        name: "Temperature"
        yAxis: yAxis1
        values: [2, 2.2, 3.3, 4.5, 6.3, 10.2]
    }
}
