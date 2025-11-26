//! Schnorr Signature Implementation for ECgFp5
//!
//! This implements Schnorr signatures using the ECgFp5 elliptic curve
//! and Poseidon2 hash function, compatible with Lighter's signing scheme.

use super::ecgfp5::{ECgFp5Point, ECgFp5Scalar, WeierstrassPoint};
use super::gfp5::GFp5;
use super::poseidon2::hash_to_quintic_extension;

/// Schnorr signature (s, e)
#[derive(Clone, Copy, Debug)]
pub struct Signature {
    pub s: ECgFp5Scalar,
    pub e: ECgFp5Scalar,
}

impl Signature {
    /// Convert signature to bytes (80 bytes: s || e)
    pub fn to_bytes(&self) -> [u8; 80] {
        let mut result = [0u8; 80];
        result[..40].copy_from_slice(&self.s.to_le_bytes());
        result[40..].copy_from_slice(&self.e.to_le_bytes());
        result
    }

    /// Create signature from bytes
    pub fn from_bytes(data: &[u8]) -> Result<Self, &'static str> {
        if data.len() != 80 {
            return Err("Signature requires 80 bytes");
        }
        Ok(Self {
            s: ECgFp5Scalar::from_le_bytes(&data[..40]),
            e: ECgFp5Scalar::from_le_bytes(&data[40..]),
        })
    }
}

/// Compute public key from private key: pk = sk * G
pub fn schnorr_pk_from_sk(sk: &ECgFp5Scalar) -> GFp5 {
    ECgFp5Point::generator().mul(sk).encode()
}

/// Sign a hashed message
///
/// # Arguments
/// * `hashed_msg` - The message hash as a GFp5 element
/// * `sk` - The private key (scalar)
///
/// # Returns
/// A Schnorr signature (s, e)
pub fn schnorr_sign_hashed_message(hashed_msg: GFp5, sk: &ECgFp5Scalar) -> Signature {
    // Sample random scalar k
    let k = ECgFp5Scalar::sample_random();

    // Compute r = k * G
    let r = ECgFp5Point::generator().mul(&k).encode();

    // Compute e = H(r || hashed_msg)
    let mut pre_image = Vec::with_capacity(10);

    // Add r components (5 elements)
    for elem in r.to_basefield_array() {
        pre_image.push(elem);
    }

    // Add hashed_msg components (5 elements)
    for elem in hashed_msg.to_basefield_array() {
        pre_image.push(elem);
    }

    let e_gfp5 = hash_to_quintic_extension(&pre_image);
    let e = ECgFp5Scalar::from_gfp5(e_gfp5);

    // Compute s = k - e * sk
    let e_sk = e.mul(sk);
    let s = k.sub(&e_sk);

    Signature { s, e }
}

/// Verify a Schnorr signature
///
/// # Arguments
/// * `pub_key` - The public key as a GFp5 element
/// * `hashed_msg` - The message hash as a GFp5 element
/// * `sig` - The signature to verify
///
/// # Returns
/// true if the signature is valid
pub fn verify_signature(pub_key: &GFp5, hashed_msg: &GFp5, sig: &Signature) -> bool {
    // Decode public key to Weierstrass point
    let pk_ws = match WeierstrassPoint::decode_fp5(*pub_key) {
        Some(p) => p,
        None => return false,
    };

    // Compute r_v = s*G + e*pk using Weierstrass coordinates
    let g_ws = WeierstrassPoint::generator();
    let r_v_point = WeierstrassPoint::mul_add2(&g_ws, &pk_ws, &sig.s, &sig.e);
    let r_v = r_v_point.encode();

    // Compute e_v = H(r_v || hashed_msg)
    let mut pre_image = Vec::with_capacity(10);

    for elem in r_v.to_basefield_array() {
        pre_image.push(elem);
    }

    for elem in hashed_msg.to_basefield_array() {
        pre_image.push(elem);
    }

    let e_v_gfp5 = hash_to_quintic_extension(&pre_image);
    let e_v = ECgFp5Scalar::from_gfp5(e_v_gfp5);

    // Check e_v == e
    e_v == sig.e
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sign_and_verify() {
        // Generate a random private key
        let sk = ECgFp5Scalar::sample_random();

        // Compute public key
        let pk = schnorr_pk_from_sk(&sk);

        // Create a test message hash
        let msg = GFp5::from_u64_array([1, 2, 3, 4, 5]);

        // Sign
        let sig = schnorr_sign_hashed_message(msg, &sk);

        // Verify
        assert!(verify_signature(&pk, &msg, &sig), "Signature should be valid");
    }

    #[test]
    fn test_invalid_signature() {
        // Generate two different private keys
        let sk1 = ECgFp5Scalar::sample_random();
        let sk2 = ECgFp5Scalar::sample_random();

        // Use pk from sk1
        let pk = schnorr_pk_from_sk(&sk1);

        // Sign with sk2
        let msg = GFp5::from_u64_array([1, 2, 3, 4, 5]);
        let sig = schnorr_sign_hashed_message(msg, &sk2);

        // Verify should fail
        assert!(!verify_signature(&pk, &msg, &sig), "Signature should be invalid");
    }
}
