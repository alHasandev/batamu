use serde::{Deserialize, Serialize};

pub const IKM_ELEMENT_COUNT: f64 = 9.0;
pub const IKM_ELEMENT_WEIGHT: f64 = 1.0 / 9.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IkmElementMeta {
    pub code: &'static str,
    pub label: &'static str,
}

pub const IKM_ELEMENTS: [IkmElementMeta; 9] = [
    IkmElementMeta {
        code: "U1",
        label: "Persyaratan",
    },
    IkmElementMeta {
        code: "U2",
        label: "Sistem, Mekanisme, dan Prosedur",
    },
    IkmElementMeta {
        code: "U3",
        label: "Waktu Penyelesaian",
    },
    IkmElementMeta {
        code: "U4",
        label: "Biaya / Tarif",
    },
    IkmElementMeta {
        code: "U5",
        label: "Produk Spesifikasi Jenis Pelayanan",
    },
    IkmElementMeta {
        code: "U6",
        label: "Kompetensi Pelaksana",
    },
    IkmElementMeta {
        code: "U7",
        label: "Perilaku Pelaksana",
    },
    IkmElementMeta {
        code: "U8",
        label: "Penanganan Pengaduan, Saran, dan Masukan",
    },
    IkmElementMeta {
        code: "U9",
        label: "Sarana dan Prasarana",
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IkmScores {
    pub u1_persyaratan: i16,
    pub u2_prosedur: i16,
    pub u3_waktu: i16,
    pub u4_biaya: i16,
    pub u5_produk: i16,
    pub u6_kompetensi: i16,
    pub u7_perilaku: i16,
    pub u8_pengaduan: i16,
    pub u9_sarana: i16,
}

impl IkmScores {
    pub fn as_array(&self) -> [i16; 9] {
        [
            self.u1_persyaratan,
            self.u2_prosedur,
            self.u3_waktu,
            self.u4_biaya,
            self.u5_produk,
            self.u6_kompetensi,
            self.u7_perilaku,
            self.u8_pengaduan,
            self.u9_sarana,
        ]
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        for score in self.as_array() {
            if !(1..=4).contains(&score) {
                return Err("Seluruh 9 unsur IKM harus bernilai antara 1 hingga 4.");
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IkmMetrics {
    pub nrr_score: f64,
    pub nrr_weighted: f64,
    pub ikm_value: f64,
    pub service_grade: String,
    pub service_label: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IkmElementBreakdown {
    pub code: String,
    pub label: String,
    pub average_score: f64,
    pub weighted_score: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IkmAggregationSummary {
    pub respondent_count: i64,
    pub nrr_weighted: f64,
    pub ikm_value: f64,
    pub service_grade: Option<String>,
    pub service_label: String,
    pub elements: Vec<IkmElementBreakdown>,
}

fn round2(val: f64) -> f64 {
    (val * 100.0).round() / 100.0
}

fn round4(val: f64) -> f64 {
    (val * 10_000.0).round() / 10_000.0
}

/// Maps an IKM score (25.00..=100.00) to PermenPANRB No. 14/2017 grade and performance label.
pub fn grade_and_label_for_ikm(ikm_value: f64) -> (&'static str, &'static str) {
    let rounded = round2(ikm_value);
    if rounded >= 88.31 {
        ("A", "Sangat Baik")
    } else if rounded >= 76.61 {
        ("B", "Baik")
    } else if rounded >= 65.00 {
        ("C", "Kurang Baik")
    } else {
        ("D", "Tidak Baik")
    }
}

/// Computes single-respondent NRR, weighted NRR, IKM value, grade, and label.
pub fn calculate_survey_metrics(scores: &IkmScores) -> IkmMetrics {
    let sum: f64 = scores.as_array().into_iter().map(f64::from).sum();
    let raw_nrr = sum / IKM_ELEMENT_COUNT;
    let ikm_value = round2(raw_nrr * 25.0);
    let (grade, label) = grade_and_label_for_ikm(ikm_value);

    IkmMetrics {
        nrr_score: round4(raw_nrr),
        nrr_weighted: round4(raw_nrr * IKM_ELEMENT_WEIGHT),
        ikm_value,
        service_grade: grade.to_owned(),
        service_label: label.to_owned(),
    }
}

/// Aggregates many survey rows into PermenPANRB 9-element NRR breakdown and overall IKM index.
pub fn aggregate_ikm_rows(rows: &[IkmScores]) -> IkmAggregationSummary {
    let mut sums = [0_i64; 9];
    for row in rows {
        for (idx, val) in row.as_array().into_iter().enumerate() {
            sums[idx] += i64::from(val);
        }
    }
    let count = i64::try_from(rows.len()).unwrap_or(i64::MAX);
    aggregate_ikm_from_sums(count, sums)
}

/// Aggregates pre-summed 9-element totals and respondent count into PermenPANRB IKM metrics.
pub fn aggregate_ikm_from_sums(respondent_count: i64, sums: [i64; 9]) -> IkmAggregationSummary {
    if respondent_count <= 0 {
        return IkmAggregationSummary {
            respondent_count: 0,
            nrr_weighted: 0.0,
            ikm_value: 0.0,
            service_grade: None,
            service_label: "Belum Ada Responden".to_owned(),
            elements: IKM_ELEMENTS
                .iter()
                .map(|meta| IkmElementBreakdown {
                    code: meta.code.to_owned(),
                    label: meta.label.to_owned(),
                    average_score: 0.0,
                    weighted_score: 0.0,
                })
                .collect(),
        };
    }

    #[allow(clippy::cast_precision_loss)]
    let count_f = respondent_count as f64;
    let mut elements = Vec::with_capacity(9);
    let mut total_weighted = 0.0;

    for (idx, meta) in IKM_ELEMENTS.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let avg = (sums[idx] as f64) / count_f;
        let weighted = avg * IKM_ELEMENT_WEIGHT;
        total_weighted += weighted;
        elements.push(IkmElementBreakdown {
            code: meta.code.to_owned(),
            label: meta.label.to_owned(),
            average_score: round4(avg),
            weighted_score: round4(weighted),
        });
    }

    let ikm_value = round2(total_weighted * 25.0);
    let (grade, label) = grade_and_label_for_ikm(ikm_value);

    IkmAggregationSummary {
        respondent_count,
        nrr_weighted: round4(total_weighted),
        ikm_value,
        service_grade: Some(grade.to_owned()),
        service_label: label.to_owned(),
        elements,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uniform_scores(val: i16) -> IkmScores {
        IkmScores {
            u1_persyaratan: val,
            u2_prosedur: val,
            u3_waktu: val,
            u4_biaya: val,
            u5_produk: val,
            u6_kompetensi: val,
            u7_perilaku: val,
            u8_pengaduan: val,
            u9_sarana: val,
        }
    }

    #[test]
    fn grade_boundaries_follow_permenpanrb_14_2017() {
        assert_eq!(grade_and_label_for_ikm(25.0), ("D", "Tidak Baik"));
        assert_eq!(grade_and_label_for_ikm(64.99), ("D", "Tidak Baik"));
        assert_eq!(grade_and_label_for_ikm(65.0), ("C", "Kurang Baik"));
        assert_eq!(grade_and_label_for_ikm(76.60), ("C", "Kurang Baik"));
        assert_eq!(grade_and_label_for_ikm(76.61), ("B", "Baik"));
        assert_eq!(grade_and_label_for_ikm(88.30), ("B", "Baik"));
        assert_eq!(grade_and_label_for_ikm(88.31), ("A", "Sangat Baik"));
        assert_eq!(grade_and_label_for_ikm(100.0), ("A", "Sangat Baik"));
    }

    #[test]
    fn calculates_single_survey_metrics() {
        let min_metrics = calculate_survey_metrics(&uniform_scores(1));
        assert_eq!(min_metrics.nrr_score, 1.0);
        assert_eq!(min_metrics.ikm_value, 25.0);
        assert_eq!(min_metrics.service_grade, "D");

        let max_metrics = calculate_survey_metrics(&uniform_scores(4));
        assert_eq!(max_metrics.nrr_score, 4.0);
        assert_eq!(max_metrics.ikm_value, 100.0);
        assert_eq!(max_metrics.service_grade, "A");

        // 3 * 5 + 4 * 4 = 31 -> 31/9 = 3.4444 -> * 25 = 86.11 (B)
        let mixed = IkmScores {
            u1_persyaratan: 4,
            u2_prosedur: 4,
            u3_waktu: 3,
            u4_biaya: 4,
            u5_produk: 3,
            u6_kompetensi: 4,
            u7_perilaku: 3,
            u8_pengaduan: 3,
            u9_sarana: 3,
        };
        let mixed_metrics = calculate_survey_metrics(&mixed);
        assert_eq!(mixed_metrics.ikm_value, 86.11);
        assert_eq!(mixed_metrics.service_grade, "B");
        assert_eq!(mixed_metrics.service_label, "Baik");
    }

    #[test]
    fn aggregates_multiple_respondents_accurately() {
        let empty = aggregate_ikm_rows(&[]);
        assert_eq!(empty.respondent_count, 0);
        assert_eq!(empty.ikm_value, 0.0);
        assert_eq!(empty.service_grade, None);
        assert_eq!(empty.elements.len(), 9);

        let r1 = uniform_scores(4);
        let r2 = uniform_scores(3);
        let agg = aggregate_ikm_rows(&[r1, r2]);
        assert_eq!(agg.respondent_count, 2);
        assert_eq!(agg.elements[0].average_score, 3.5);
        assert_eq!(agg.ikm_value, 87.5);
        assert_eq!(agg.service_grade.as_deref(), Some("B"));
    }
}
