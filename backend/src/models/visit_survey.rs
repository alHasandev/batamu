use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::Enum;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::domain::ikm::{IkmScores, calculate_survey_metrics};
use crate::models::{Agency, Department, User, UserRole, Visit};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SurveyChannel {
    WebTracking,
    Kiosk,
}

#[model]
pub struct VisitSurvey {
    pub id: Uuid,
    pub agency_id: Uuid,
    pub department_id: Uuid,
    pub visit_id: Uuid,
    pub u1_persyaratan: i16,
    pub u2_prosedur: i16,
    pub u3_waktu: i16,
    pub u4_biaya: i16,
    pub u5_produk: i16,
    pub u6_kompetensi: i16,
    pub u7_perilaku: i16,
    pub u8_pengaduan: i16,
    pub u9_sarana: i16,
    pub nrr_score: f64,
    pub ikm_value: f64,
    pub service_grade: String,
    pub feedback_comment: Option<String>,
    pub submitted_channel: SurveyChannel,
    #[default]
    pub submitted_at: Timestamp,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub agency: BelongsTo<Agency>,
    #[belongs_to]
    pub department: BelongsTo<Department>,
    #[belongs_to]
    pub visit: BelongsTo<Visit>,
}

impl VisitSurvey {
    pub fn scores(&self) -> IkmScores {
        IkmScores {
            u1_persyaratan: self.u1_persyaratan,
            u2_prosedur: self.u2_prosedur,
            u3_waktu: self.u3_waktu,
            u4_biaya: self.u4_biaya,
            u5_produk: self.u5_produk,
            u6_kompetensi: self.u6_kompetensi,
            u7_perilaku: self.u7_perilaku,
            u8_pengaduan: self.u8_pengaduan,
            u9_sarana: self.u9_sarana,
        }
    }
}

pub struct VisitSurveyPolicy;

#[policy]
impl VisitSurveyPolicy {
    pub fn view(user: &User, survey: &VisitSurvey) -> Access {
        if !user.is_active {
            return Access::deny("Akun pengguna tidak aktif.");
        }
        if user.role == UserRole::SuperAdmin {
            return Access::allow();
        }
        if user.role == UserRole::Executive && user.agency_id.is_none() {
            return Access::allow();
        }
        if user.agency_id != Some(survey.agency_id) {
            return Access::deny_as_not_found();
        }
        if matches!(user.role, UserRole::AgencyAdmin | UserRole::Executive) {
            Access::allow()
        } else {
            Access::deny("Hanya Admin OPD atau Pimpinan yang dapat melihat laporan survei IKM.")
        }
    }
}

#[factory(VisitSurvey)]
pub struct VisitSurveyFactory;

impl VisitSurveyFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<VisitSurvey> {
        let scores = IkmScores {
            u1_persyaratan: 4,
            u2_prosedur: 4,
            u3_waktu: 3,
            u4_biaya: 4,
            u5_produk: 4,
            u6_kompetensi: 4,
            u7_perilaku: 4,
            u8_pengaduan: 3,
            u9_sarana: 4,
        };
        let metrics = calculate_survey_metrics(&scores);
        let now = laravel::now().timestamp();

        create!(VisitSurvey {
            agency: Agency::factory(),
            department: Department::factory(),
            visit: Visit::factory(),
            u1_persyaratan: scores.u1_persyaratan,
            u2_prosedur: scores.u2_prosedur,
            u3_waktu: scores.u3_waktu,
            u4_biaya: scores.u4_biaya,
            u5_produk: scores.u5_produk,
            u6_kompetensi: scores.u6_kompetensi,
            u7_perilaku: scores.u7_perilaku,
            u8_pengaduan: scores.u8_pengaduan,
            u9_sarana: scores.u9_sarana,
            nrr_score: metrics.nrr_score,
            ikm_value: metrics.ikm_value,
            service_grade: metrics.service_grade,
            feedback_comment: Some("Pelayanan tertib dan ramah.".to_owned()),
            submitted_channel: SurveyChannel::WebTracking,
            submitted_at: now,
        })
    }

    pub fn for_visit(self, visit: &Visit) -> Self {
        let visit_id = visit.id;
        let agency_id = visit.agency_id;
        let department_id = visit.department_id;
        self.state(move |survey, _| {
            survey
                .visit_id(visit_id)
                .agency_id(agency_id)
                .department_id(department_id)
        })
    }
}
