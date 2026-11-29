// A scroll legend: twelve series on one line, a page at a time.
import Ljos.Charts

Demo {
    Legend {
        kind: "scroll"
        top: "8"
    }
    CategoryAxis {
        categories: ["Q1", "Q2", "Q3", "Q4"]
    }
    ValueAxis {}
    LineSeries { name: "Reykjavík"; values: [12, 14, 16, 18] }
    LineSeries { name: "Akureyri"; values: [23, 26, 29, 32] }
    LineSeries { name: "Ísafjörður"; values: [34, 38, 42, 46] }
    LineSeries { name: "Egilsstaðir"; values: [42, 44, 46, 48] }
    LineSeries { name: "Vestmannaeyjar"; values: [53, 56, 59, 62] }
    LineSeries { name: "Höfn"; values: [64, 68, 72, 76] }
    LineSeries { name: "Selfoss"; values: [72, 74, 76, 78] }
    LineSeries { name: "Borgarnes"; values: [83, 86, 89, 92] }
    LineSeries { name: "Húsavík"; values: [8, 12, 9, 14] }
    LineSeries { name: "Siglufjörður"; values: [18, 15, 21, 19] }
    LineSeries { name: "Stykkishólmur"; values: [28, 31, 27, 33] }
    LineSeries { name: "Grindavík"; values: [38, 35, 40, 44] }
}
