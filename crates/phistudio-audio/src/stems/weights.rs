//! Byte ranges in pinned, upstream Open-Unmix CPU checkpoints.
//! The checkpoint's pickle metadata is never interpreted at runtime.

use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::io::Read;

pub struct Checkpoint {
    pub file: &'static str,
    pub url: &'static str,
    pub bytes: usize,
    pub sha256: &'static str,
    pub(super) scale: [usize; 4],
    pub(super) dense: [[usize; 5]; 3],
    pub(super) lstm: [[[usize; 4]; 2]; 3],
}

impl Checkpoint {
    pub fn read(&self, reader: impl Read) -> Result<Vec<u8>> {
        let mut bytes = Vec::with_capacity(self.bytes);
        reader.take(self.bytes as u64 + 1).read_to_end(&mut bytes)?;
        self.verify(&bytes)?;
        Ok(bytes)
    }

    pub fn verify(&self, bytes: &[u8]) -> Result<()> {
        ensure!(bytes.len() == self.bytes, "Incomplete separation model");
        ensure!(
            format!("{:x}", Sha256::digest(bytes)) == self.sha256,
            "Separation model checksum mismatch"
        );
        Ok(())
    }

    pub(super) fn tensor(bytes: &[u8], offset: usize, count: usize) -> Result<Vec<f32>> {
        Ok(bytes
            .get(offset..offset + count * 4)
            .context("Missing Open-Unmix tensor")?
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(f32::from_le_bytes)
            .collect())
    }
}

pub(super) const UMX_VOCALS: Checkpoint = Checkpoint {
    file: "vocals-c8df74a5.pth",
    url: "https://zenodo.org/api/records/3340804/files/vocals-c8df74a5.pth/content",
    bytes: 35637796,
    sha256: "c8df74a528f7bd3be90e21e9ec734d43da3a8f9c58cbb95ac5c17b0ecb52b217",
    scale: [18948860, 18971232, 6632, 19009988],
    dense: [
        [27433484, 16908, 18964, 21020, 23076],
        [33524244, 19018192, 19022320, 14836, 19020248],
        [19024376, 35621404, 18954816, 18993588, 18977188],
    ],
    lstm: [
        [
            [1073732, 25148, 3170892, 3174996],
            [3179100, 5276260, 6324844, 6328948],
        ],
        [
            [6333052, 8430212, 9478796, 9482900],
            [9487004, 11584164, 12632748, 12636852],
        ],
        [
            [12640956, 14738116, 15786700, 15790804],
            [15794908, 17892068, 18940652, 18944756],
        ],
    ],
};

pub(super) const HQ_VOCALS: Checkpoint = Checkpoint {
    file: "vocals-b62c91ce.pth",
    url: "https://zenodo.org/api/records/3267291/files/vocals-b62c91ce.pth/content",
    bytes: 35637796,
    sha256: "b62c91cedbc7a066f1778ead5b5cecb377aa3a46a31af1cce7c5c8769339d083",
    scale: [27216756, 27222712, 27228668, 27236872],
    dense: [
        [21060380, 21031616, 6632, 21050068, 5263904],
        [18934456, 21056268, 21052156, 21058324, 21054212],
        [27245092, 27151140, 27167540, 27183940, 27200340],
    ],
    lstm: [
        [
            [10529392, 17881768, 18930352, 13679240],
            [13683344, 12626552, 13675136, 1061376],
        ],
        [
            [1065480, 8688, 1057272, 3162640],
            [3166744, 7367224, 8415808, 5265960],
        ],
        [
            [5270064, 9476704, 10525288, 15780504],
            [15784608, 8419912, 9468496, 9472600],
        ],
    ],
};

pub(super) const HQ_DRUMS: Checkpoint = Checkpoint {
    file: "drums-9619578f.pth",
    url: "https://zenodo.org/api/records/3267291/files/drums-9619578f.pth/content",
    bytes: 35637796,
    sha256: "9619578f885c54737cb0234f9f9a4a679ee4f31438fd77fd1dbe02bb16c2da0a",
    scale: [22977280, 22983236, 22989192, 22997396],
    dense: [
        [16837304, 2120216, 4221504, 4223560, 2122272],
        [14723744, 6322776, 6324832, 6326888, 6328944],
        [6331016, 16820904, 22928064, 22960864, 22944464],
    ],
    lstm: [
        [
            [4225616, 18944, 1067528, 10736],
            [2124344, 1071632, 14840, 6632],
        ],
        [
            [23026100, 25123260, 23021996, 26171844],
            [26175948, 28273108, 29321692, 29325796],
        ],
        [
            [29329900, 31427060, 32475644, 32479748],
            [32483852, 34581012, 35629596, 35633700],
        ],
    ],
};

pub(super) const HQ_BASS: Checkpoint = Checkpoint {
    file: "bass-8d85a5bd.pth",
    url: "https://zenodo.org/api/records/3267291/files/bass-8d85a5bd.pth/content",
    bytes: 35637796,
    sha256: "8d85a5bd3f996a8867fca0e8442e077e5a3f5ec747a6112742452a8f347b39c8",
    scale: [35609484, 35615440, 35621396, 35629600],
    dense: [
        [5274188, 8704, 3156504, 3158560, 6632],
        [3177028, 11367004, 11369060, 11364948, 11371116],
        [11373188, 35560268, 29231860, 35576668, 35593068],
    ],
    lstm: [
        [
            [10760, 2107920, 19765900, 19774108],
            [19778212, 21875372, 19770004, 25021116],
        ],
        [
            [22923956, 25025220, 26073804, 26077908],
            [26082012, 28179172, 29227756, 29248260],
        ],
        [
            [29252364, 31349524, 32398108, 32402212],
            [32406316, 34503476, 35552060, 35556164],
        ],
    ],
};

pub(super) const HQ_OTHER: Checkpoint = Checkpoint {
    file: "other-b52fbbf7.pth",
    url: "https://zenodo.org/api/records/3267291/files/other-b52fbbf7.pth/content",
    bytes: 35637796,
    sha256: "b52fbbf76479e752bd72e02304c602ac7802aa5bfbfb9cd12054b2695d5093ab",
    scale: [14580372, 14586328, 14592284, 14600488],
    dense: [
        [23044, 14608692, 14610748, 14612804, 14614860],
        [33540644, 6113804, 6115860, 6117916, 6119972],
        [6122044, 14514756, 14531156, 14547556, 14563956],
    ],
    lstm: [
        [
            [14616932, 16714092, 17762676, 17766780],
            [18823572, 20920732, 21969316, 18819468],
        ],
        [
            [21973420, 17770884, 24070580, 24074684],
            [24078788, 26175948, 27224532, 27228636],
        ],
        [
            [27232740, 29329900, 30378484, 30382588],
            [30386692, 32483852, 33532436, 33536540],
        ],
    ],
};
