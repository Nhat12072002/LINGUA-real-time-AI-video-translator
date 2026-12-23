//! The packs of the quick translation: small models that Mozilla has trained for Firefox.
//!
//! A pack translates between English and one other language. The files stay packed on the disk.
//! The list of all models is `db/models.json` in the same public store.

use super::{CatalogEntry, ModelFile};
use lingua_types::LocalModelKind;

macro_rules! pack {
    ($language:literal, $name:literal, $quality:literal, {
        $($run:literal: [$(($file:literal, $size:literal, $sha256:literal)),* $(,)?]),* $(,)?
    }) => {
        CatalogEntry {
            id: concat!("quick-", $language),
            kind: LocalModelKind::QuickTranslation,
            name: concat!("Quick ", $name, " translation"),
            description: concat!(
                "Translates between ", $name, " and English in a few hundredths of a second, so that subtitles \
                 appear while somebody is still speaking. Two packs together translate between their languages."
            ),
            languages: &[$language, "en"],
            license: "MPL-2.0",
            license_url: "https://www.mozilla.org/en-US/MPL/2.0/",
            source_url: "https://github.com/mozilla/translations",
            speed: 5,
            quality: $quality,
            recommended: false,
            // One training for each direction.
            revision: concat!($($run, " "),*),
            files: &[$($(ModelFile {
                path: concat!($file, ".gz"),
                url: concat!(
                    "https://storage.googleapis.com/moz-fx-translations-data--303e-prod-translations-data/models/",
                    $run, "/exported/", $file, ".gz"
                ),
                size: $size,
                sha256: $sha256,
            },)*)*],
        }
    };
}

/// The packs with a lower quality lose the meaning of a line more often than the large model. See
/// `quick_is_good_enough` for the numbers.
pub const PACKS: &[CatalogEntry] = &[
    pack!("vi", "Vietnamese", 3, {
        "vi-en/spring-2024_Nc0SHbrgQaiFt4_FmKBXOA": [
            ("lex.50.50.vien.s2t.bin", 1_887_658, "46a1a63af1fc0828e34ee23a2b2bc3daecf8ea30681a1b21dcb2461c61d1076f"),
            ("model.vien.intgemm.alphas.bin", 12_914_609, "30239a051e58cbc0f8e256b46b9234a2a59b714bb09c091897f92786942e9861"),
            ("vocab.vien.spm", 375_643, "cb532c07aeeb22e22f1319b0cff91659e7e8a8bbfd67b18f1eb513d277368474"),
        ],
        "en-vi/test_prompsit_Ep8JhBQ3QRizDT91JVy8KQ": [
            ("lex.50.50.envi.s2t.bin", 2_246_027, "12e8809c89d33dd1052c1619733d84fb7be9f49e5e72102e71fcf9f13c47737a"),
            ("model.envi.intgemm.alphas.bin", 24_244_705, "0c0c339e218ca55ee577e4f0f800ba5bd0ad57f76ac940978e95663cf36bbe4a"),
            ("vocab.envi.spm", 400_183, "497f3de63d59fd9f89bafc5e215e5cc8a308981f49a94de813c8fd0490885e25"),
        ],
    }),
    pack!("zh-Hans", "Simplified Chinese", 3, {
        "zh-en/cjk_icu_base_LQeOIbF7Sbq3XA8lsRPotw": [
            ("lex.50.50.zhen.s2t.bin", 4_824_122, "b1bef5f75f5068877afdb2db0eeb670129165976bfa2af4889928f59c264b7b9"),
            ("model.zhen.intgemm.alphas.bin", 44_369_188, "820f50dc36b1e25c97208fff0470bae7fda62bd6f371c4c4bf94947a9de58497"),
            ("vocab.zhen.spm", 738_862, "fd0cc08ddcbe480e3be06e6a86cb8aaf75f946263a5d9fc7d2773a197990cfb2"),
        ],
        "en-zh/llmaat_finetune10M_qe8_f2_ByQcSxGXQRqGi-UTxYE43g": [
            ("lex.50.50.enzh.s2t.bin", 2_536_039, "806f75821c0b838f4a8f4afe5bab3db8289cb7e5187753ba04c3bceadd75687a"),
            ("model.enzh.intgemm.alphas.bin", 33_375_922, "7f255403b3bb2502f08ac4d5ca397a8a5a13f899d2f2e987a4934e089d241d16"),
            ("srcvocab.enzh.spm", 407_784, "7846e3c236388390f4e5d321f8413d67f34c1bab5f066165eeb673bfd07607cc"),
            ("trgvocab.enzh.spm", 425_748, "4d641ce165b1f8478ee2ffb5149d2d46fab3779dc8fa1e9b97f9af1d2206c091"),
        ],
    }),
    pack!("zh-Hant", "Traditional Chinese", 3, {
        "zh_hant-en/zh_hant_openlid_zh_tw_lr0002_WJi5Ozi7SZWC6hgfD5GhTA": [
            ("lex.50.50.zh_hanten.s2t.bin", 3_268_812, "69046bfea1a70a556b5669be3c014958698683ef3c3f00b8dfd5c6b4e8f4f8ca"),
            ("model.zh_hanten.intgemm.alphas.bin", 33_653_648, "07af851b5a9160e84f3327e6f6151725e2712bed7b6b86edde5920fae107e55b"),
            ("srcvocab.zh_hanten.spm", 423_691, "e28a5484fce525e13a6cde4737b2fac08cb3c9cc60c13da9a6395c38833f7936"),
            ("trgvocab.zh_hanten.spm", 408_143, "071d675ee1a1b5faffbde94910814998f187df9717b007ae56d54d0a6ae791ac"),
        ],
        "en-zh_hant/zh_hant_llmaat_finetune10M_qe8_f2_aQ8azdOMQOSBVjBDOVDIZQ": [
            ("lex.50.50.enzh_hant.s2t.bin", 2_290_215, "b254c97043a9ba5ff2791abac8b411dc024de6257576745a522ccc6c92421870"),
            ("model.enzh_hant.intgemm.alphas.bin", 33_291_007, "79cb710e5e66bb0490368bf158f42aff800a0f9ef2f6449d98dfb654f2d02669"),
            ("srcvocab.enzh_hant.spm", 404_976, "5ad55cf62d3e8b0a1cefacc0086b1ceb26d0df6415205714effa76bbb1a3063b"),
            ("trgvocab.enzh_hant.spm", 416_659, "324622c18601da5784569eeda74b77e5ae96b164657eb8029a9dabfdcd29803b"),
        ],
    }),
    pack!("ja", "Japanese", 3, {
        "ja-en/cjk_icu_base_U4VUAW3STh-bF0Sr-dX69g": [
            ("lex.50.50.jaen.s2t.bin", 4_819_431, "266617374a94add490a115f0594c0df18bbb696c94a056b396ddc53e5393dc7b"),
            ("model.jaen.intgemm.alphas.bin", 43_084_737, "483c9ad18e85fd0a8ccb15b305daf7929ee939abd606fdb55a4cacfa89a5be1f"),
            ("vocab.jaen.spm", 746_616, "339c8df4205f81e6a192ef2f7d1bbea928c183a2b07878723df895cf23daedac"),
        ],
        "en-ja/llmaat_finetune10M_qe8_f2_ApiGGQIwTKuF9i_k3n9Q2Q": [
            ("lex.50.50.enja.s2t.bin", 2_341_409, "7966382f7a9ba15993c67721526921d8901caa0f8add56eff04e4bb327d57c11"),
            ("model.enja.intgemm.alphas.bin", 33_052_218, "99fc8fc120189930beadacb2eef4b049d0794ac6132d1266340e457c95730368"),
            ("srcvocab.enja.spm", 404_352, "12d8ffc83fc0bb61494d95701f6a298bbad5c999a043d4a48a1c1bd61e092167"),
            ("trgvocab.enja.spm", 431_278, "be7fec234b5fc94616276ee6cca69f3a8cbfa6762fdf278dfc6b11eaf669cc48"),
        ],
    }),
    pack!("ko", "Korean", 3, {
        "ko-en/cjk_retrain_base-memory_QgYNtG3BTzKBFSV1wl06Pg": [
            ("lex.50.50.koen.s2t.bin", 4_381_854, "92d595d9e7cab334cf4560c4f66d0439bc4b9aeb644852f4eb280ccaf9aed587"),
            ("model.koen.intgemm.alphas.bin", 32_152_814, "1fa9af76c6a954fce14243d698c02edea38b74b1f3d149ca6a4d7f8f88ba1b92"),
            ("vocab.koen.spm", 706_864, "3b17fba7f58bde82f4ebd7ea0f51fa96fc22c8c5c20a4e905e0498f6da0ca46c"),
        ],
        "en-ko/cjk_retrain_base-memory_GP50C3MpQ9apCWZOW-f3PA": [
            ("lex.50.50.enko.s2t.bin", 3_471_311, "062ceb1b1173f81c5ece40fb45affb5b7cbd8eaaf295e5744647d0e94b04beef"),
            ("model.enko.intgemm.alphas.bin", 33_738_001, "91ebb959edc11b6ff63d28b5e237106047673e5be2dfec99169352fd98f0f1be"),
            ("srcvocab.enko.spm", 402_480, "2227e5841e4376a3de47010a22f77762d9259c7459959744f2505721b93134a3"),
            ("trgvocab.enko.spm", 412_614, "676f821c4e0bab2f6b5af0e38fffdb7c053ad74ffa5a3e822e55fd2370af4008"),
        ],
    }),
    pack!("th", "Thai", 3, {
        "th-en/new-opuscleaner-en-th_aIiNAAZbRny4ODcYGOMlEA": [
            ("lex.50.50.then.s2t.bin", 2_239_323, "5208d8211cedf98618b096e53367034e6a58862713afc6037e47405a0b3dcb4a"),
            ("model.then.intgemm.alphas.bin", 22_974_117, "16b0406382e6f0f2602fea63c517519173b647ea93fb130dcfe221f94cbc3126"),
            ("vocab.then.spm", 451_231, "75744883f180dbe53b5298e1b7bc3b24083ce1a3dfa54911306347f96bb897c6"),
        ],
        "en-th/new-opuscleaner-en-th-onestage-topk10_WIvJuHhrSyiXLtJBJOUrsA": [
            ("lex.50.50.enth.s2t.bin", 1_601_933, "ae7b432685ed724d9f663e0b5b8fe834982597c679fb6f5afb2045d60cbd1d19"),
            ("model.enth.intgemm.alphas.bin", 22_976_729, "8e736bcca5844f977ee1ee653167e17bbc73d94e50bad18108335dba0b8b9837"),
            ("vocab.enth.spm", 450_379, "afa8d8be186df4c9b4acb684d9473e2dfd9f33e4f12b862fcef8cec34d323ecd"),
        ],
    }),
    pack!("fr", "French", 4, {
        "fr-en/retrain_hr_EFgIftH_RrCyzl5gjemVNg": [
            ("lex.50.50.fren.s2t.bin", 2_649_934, "395aa7767220e1bcfc085f2b2787ff98005d0075e55451f1e0832885e3d9642a"),
            ("model.fren.intgemm.alphas.bin", 23_175_075, "06b1eeedd3944260d00a393d12ec7192490c5b7c930b97212faf4d5f5c90a2ee"),
            ("vocab.fren.spm", 409_706, "8d15b219ffd32327b4cabf0d94a05a4fecb8923a4f386badbcbe5e86ede453a7"),
        ],
        "en-fr/retrain_hr_NLIxDbE1TBGyOTI-zwZagw": [
            ("lex.50.50.enfr.s2t.bin", 2_297_334, "055987f0b585b61c4914fb4469e2392fda0b25d3f7784275974f920e7b631997"),
            ("model.enfr.intgemm.alphas.bin", 23_045_432, "22cdaf3dc9a1da6e5818b5576737182467f3cd97e6fd6f94e4273eb7b56d1e3f"),
            ("vocab.enfr.spm", 409_706, "5dcadaad8191fb4eb7677bce07098a20221dec95976a4db796f3a17cc82b4541"),
        ],
    }),
    pack!("de", "German", 4, {
        "de-en/retrain_hr2_WZOW24i4QJmIib61LeHfwg": [
            ("lex.50.50.deen.s2t.bin", 2_626_658, "231e9caf62e0e867775d5f4c1f4cfae21e37c70d9bf2bd628fa468aeeb2ba869"),
            ("model.deen.intgemm.alphas.bin", 22_403_755, "38b245bcfc23f6d61fd98a187436ea1320a38f41896df411b103df3e83f51681"),
            ("vocab.deen.spm", 413_879, "88dcd7fdbf20dc60837ce837244d0d55b20f7079f2cbd2ba8e63530632028310"),
        ],
        "en-de/retrain_hr_fix_names_SCgGhxUPQ2WAECHLRtzrMg": [
            ("lex.50.50.ende.s2t.bin", 2_314_750, "0370d79cda6fed5dfa8f9b2a0009459bd2766893825bb5b8b5114169d18da6c4"),
            ("model.ende.intgemm.alphas.bin", 22_992_073, "e3a74458faba3ab2752ed8355c5e3979f13395279c8fc1bd3f54a3c2316e4975"),
            ("vocab.ende.spm", 413_879, "3b2ddbfac73f994f151a8994447d6b3d41ab0d3435da56f79c233f34d03e45c2"),
        ],
    }),
    pack!("es", "Spanish", 4, {
        "es-en/retrain_hr_HbNjJ60BTwmVTbhfFxuduA": [
            ("lex.50.50.esen.s2t.bin", 2_543_246, "3d7856bfa3b12804bdc80f12fd828fd9062c462113ab73fbf87c5c3b68420813"),
            ("model.esen.intgemm.alphas.bin", 23_288_494, "54247f1e057180bca1d404dfd5c12836f65bc96cef7af98e59e55acb8bd093b1"),
            ("vocab.esen.spm", 409_312, "1658b529b8858cf2e1e8cef2c4e2d69654d77b5f714ac52205864b336dfeb3ee"),
        ],
        "en-es/retrain_hr_fix_names_CUAEXUHoQum_cFqh-ZAryw": [
            ("lex.50.50.enes.s2t.bin", 2_265_250, "37a067966f28ff0ba430fddb7412bc5b07afa2cd2fd5a46d9ad74045a1a06380"),
            ("model.enes.intgemm.alphas.bin", 22_698_792, "fe4025fde24a4d5f80533cfb7acd53d0eb7f194dfc2d8f427f0d4563cfb6ac06"),
            ("vocab.enes.spm", 409_312, "ae2760c04bc6eb5362b16e5c2f145c376bb04bac421c33ba3c0766805e6f03b3"),
        ],
    }),
    pack!("pt", "Portuguese", 4, {
        "pt-en/retrain_hr_drxrs5bGSsOWvfK9lyZISw": [
            ("lex.50.50.pten.s2t.bin", 2_487_847, "b31185389533a97177cbf68ea756b78bfbaa24d31a865d72c6ed203fa414b2f6"),
            ("model.pten.intgemm.alphas.bin", 22_700_409, "f2d2bb46d452cef561d35504bd198fa6c6ffc47187ee987406a2ac05d9c3935f"),
            ("vocab.pten.spm", 408_686, "28c9eb4fb13f8eb661f6bb098560a1bf368d25ff890275028ea9d4f3f97b0416"),
        ],
        "en-pt/retrain_hr_fix_names_Vnb0RUXTTd67hR-oLHM3eg": [
            ("lex.50.50.enpt.s2t.bin", 2_117_608, "265cff4ca31d3fc95628181de98cf668868b44903d69680284dc456aa4191545"),
            ("model.enpt.intgemm.alphas.bin", 23_340_019, "afb5ae08a2e40b622cd191584cca1df00721fea43de85cec74191fc180370f08"),
            ("vocab.enpt.spm", 408_686, "c2fbaf26f10563c77fa95cca465ad3666f61dd08bfaef5bb170abd582901f389"),
        ],
    }),
    pack!("it", "Italian", 4, {
        "it-en/retrain_hr_d1nPDwVeSD6t-HdtWA4xNg": [
            ("lex.50.50.iten.s2t.bin", 2_532_929, "504877085b31edfa3d31a1918a9a42c20fcbf85ff018caf46c54641db5538e62"),
            ("model.iten.intgemm.alphas.bin", 23_301_774, "0bc7221c2730723ac4477e8aa1d1d5bd0b9c3450cb8d006a6f86fe5da9129c27"),
            ("vocab.iten.spm", 407_598, "df05fae498f519a828eb388cd08ec1b7205a8bcaf2405a5feb9f5e30c49a0977"),
        ],
        "en-it/retrain_hr_fix_names_GPSr_u8PSmC9fOx1ZDCHoA": [
            ("lex.50.50.enit.s2t.bin", 2_209_348, "cd7ef06c0b872c15286a9796f105eb62693f14665490546ac70ce1c6c8f16d47"),
            ("model.enit.intgemm.alphas.bin", 23_892_889, "cfff470e9f29e27132723589a8bc985648f92773410e5f6fc43293d9e19f97f1"),
            ("vocab.enit.spm", 407_598, "8f99a6f493bf7e1a03fbba19928d7dc7bf9a1b7938238467f3e80a58c0d50485"),
        ],
    }),
    pack!("ru", "Russian", 4, {
        "ru-en/next26_RSpwfHrcSUC_rKTnhOEXzw": [
            ("lex.50.50.ruen.s2t.bin", 2_139_703, "012674431e3a248e5f647e88e254331eca37f661960ea82ceb93dab78850ccd8"),
            ("model.ruen.intgemm.alphas.bin", 22_805_722, "1dc70ffc7dce84d46ad13b8c1908c46f0dfbf4e2ed1daaffb8b8b04315e00aa3"),
            ("vocab.ruen.spm", 441_622, "20f7d8032b12a7c1bba99784fca60ccf1d49e782f3cad8791e8cf0c2063b334c"),
        ],
        "en-ru/retrain_base-memory_KJ23-iDVTcymG1ZldWY17w": [
            ("lex.50.50.enru.s2t.bin", 1_378_563, "9c111984d8207f8dc6b9dd5c17ab4d18042f7c0e34105a09a35909538facc958"),
            ("model.enru.intgemm.alphas.bin", 21_988_864, "e766bc83434f4a9ff4110abe5450043a62cd402c6a7a8bca5e3e4d83b408dcb4"),
            ("vocab.enru.spm", 419_005, "9aa498dce5d27c02ac998c646c51a7475a421500ecdbbd1dff9ff3e77e64b21c"),
        ],
    }),
    pack!("ar", "Arabic", 4, {
        "ar-en/retrain_base-memory_X9fDxFreTOCslPKzb1CXTg": [
            ("lex.50.50.aren.s2t.bin", 2_259_861, "59335a02934f19f5e9bf171de9db8b73b5e95a69dce03a7d2fe6e9e43e3f849e"),
            ("model.aren.intgemm.alphas.bin", 23_224_456, "31e032a402a8463a1e19c8e355529f73c0732926b22b1eadc8bade39ecc23a80"),
            ("vocab.aren.spm", 416_700, "c379c52857c2f0886ae52a255ac770e5992524782ee20bb0966deca079e9595f"),
        ],
        "en-ar/retrain_base-memory_G3CmhwG_TZext3cys-udHg": [
            ("lex.50.50.enar.s2t.bin", 1_639_219, "b7466406d7f5e0c493bc65dc7de221aa3e6cd7f95c6fc7dd1e73759520c937ac"),
            ("model.enar.intgemm.alphas.bin", 22_857_819, "88e85e33403cda6b1a529f32dc30c0977a4234285d6f8340e0d630da21b176e5"),
            ("vocab.enar.spm", 418_930, "3a4b9e81c0f73ef8ed02c254b3ae99d64f8265afa54a6b838a0870bb4f9d0369"),
        ],
    }),
    pack!("hi", "Hindi", 3, {
        "hi-en/h1-2025_IcUQD-GbSJWB6WV08oDoEw": [
            ("lex.50.50.hien.s2t.bin", 2_319_675, "9647fd7a38db4bafa549f73bf34cabd5a415cd34f3acd7212fced93f163dbd49"),
            ("model.hien.intgemm.alphas.bin", 12_752_013, "d30d257188bec64fceeb37483a6be8c54f1246583ad4e4f99dda174b630afeb3"),
            ("vocab.hien.spm", 430_096, "7554161ff543abf09200b4feec83328259b0acb0e58003d834ad43bac47f6124"),
        ],
        "en-hi/h1-2025_KoJuCNf_Q42R2Bz6j2jlOQ": [
            ("lex.50.50.enhi.s2t.bin", 1_690_062, "ce5f1dd9d4fb343cb6e0da91e4603e50b673b91ea22b50b959a0dc199d4e9dd9"),
            ("model.enhi.intgemm.alphas.bin", 12_736_263, "751032330fe04b9dd4e1245c4dcf8f58dd6836daa7ed3f3b93be52eb1fca9ba4"),
            ("vocab.enhi.spm", 430_026, "bb3bf8252b14fa57100beb371824cf51a7281e833a3becec135721fe679ce076"),
        ],
    }),
    pack!("id", "Indonesian", 4, {
        "id-en/spring-2024_Yl0wXq-iQE6G9PpA3AQfcg": [
            ("lex.50.50.iden.s2t.bin", 1_818_222, "029091e65df311e17c7e5a199505372dc3892937046b918ac18695aede08e344"),
            ("model.iden.intgemm.alphas.bin", 13_010_657, "625c237e7d1cdc12b0d9e2e666c0d3b674e13d50461268467aaa0b78c2cc5d93"),
            ("vocab.iden.spm", 379_859, "74daf618f0c78d508fda867f30983e9e5679a4e21c4cd42f5dcd5e501448f48e"),
        ],
        "en-id/spring-2024_bbjDBFoDTNGSUo2if3ET_A": [
            ("lex.50.50.enid.s2t.bin", 1_734_565, "41853979c81022487542eceed4994078bd144c63fff84a421616f3cc8f3162c1"),
            ("model.enid.intgemm.alphas.bin", 12_503_257, "08bf854041ee20e955c013f17d86ae562b29388304151071e176b579e78fb0be"),
            ("vocab.enid.spm", 379_806, "49af04de6f0e3c21afcb274e7a6931c8f9efae38932e2671b692bf1b6f6d279b"),
        ],
    }),
];
