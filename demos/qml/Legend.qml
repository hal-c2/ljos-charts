// Many series and a legend that wraps; one starts hidden.
import Ljos.Charts

Demo {
    Legend {
        hidden: ["Gamma"]
    }
    CategoryAxis {
        categories: ["Q1", "Q2", "Q3", "Q4"]
    }
    ValueAxis {}
    LineSeries {
        name: "Alpha"
        values: [12, 14, 16, 18]
    }
    BarSeries {
        name: "Beta"
        values: [23, 26, 29, 32]
    }
    LineSeries {
        name: "Gamma"
        values: [34, 38, 42, 46]
    }
    BarSeries {
        name: "Delta"
        values: [42, 44, 46, 48]
    }
    LineSeries {
        name: "Epsilon"
        values: [53, 56, 59, 62]
    }
    BarSeries {
        name: "Zeta"
        values: [64, 68, 72, 76]
    }
    LineSeries {
        name: "Eta"
        values: [72, 74, 76, 78]
    }
    BarSeries {
        name: "Theta"
        values: [83, 86, 89, 92]
    }
}
