package dev.kauneckas.swarmed.notices

import java.math.BigInteger
import java.nio.ByteBuffer
import java.security.AlgorithmParameters
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import java.security.spec.ECParameterSpec
import java.security.spec.ECPoint
import java.security.spec.ECPublicKeySpec
import java.util.Base64
import javax.crypto.Cipher
import javax.crypto.KeyAgreement
import javax.crypto.Mac
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

private const val CURVE = "secp256r1"
private const val HALF = 32
private const val LAST_RECORD: Byte = 2
private const val RECORD = 4096
private const val TAG_BITS = 128
private const val UNCOMPRESSED: Byte = 4

/**
 * This [text] as a host sends it, by RFC 8291, for the phone whose public [key] and [secret] these are.
 * It is written out here, since the library's own code would agree with itself about anything.
 */
internal fun encryptedAsAHost(
    text: ByteArray,
    key: String,
    secret: String,
): ByteArray {
    val phones = key.decoded()
    val pair = KeyPairGenerator.getInstance("EC").apply { initialize(ECGenParameterSpec(CURVE)) }
    val own = pair.generateKeyPair()
    val hosts = (own.public as ECPublicKey).w.bytes()
    val shared =
        KeyAgreement
            .getInstance("ECDH")
            .apply {
                init(own.private)
                doPhase(phones.asKey(), true)
            }.generateSecret()
    val salt = ByteArray(16) { it.toByte() }
    val about = "WebPush: info\u0000".toByteArray() + phones + hosts
    val made = derived(derived(secret.decoded(), shared), about + 1)
    val both = derived(salt, made)
    val content = derived(both, "Content-Encoding: aes128gcm\u0000".toByteArray() + 1).copyOf(16)
    val nonce = derived(both, "Content-Encoding: nonce\u0000".toByteArray() + 1).copyOf(12)
    val cipher = Cipher.getInstance("AES/GCM/NoPadding")
    cipher.init(
        Cipher.ENCRYPT_MODE,
        SecretKeySpec(content, "AES"),
        GCMParameterSpec(TAG_BITS, nonce),
    )
    val size = ByteBuffer.allocate(Int.SIZE_BYTES).putInt(RECORD).array()
    return salt + size + hosts.size.toByte() + hosts + cipher.doFinal(text + LAST_RECORD)
}

private fun derived(
    key: ByteArray,
    from: ByteArray,
): ByteArray {
    val mac = Mac.getInstance("HmacSHA256")
    mac.init(SecretKeySpec(key, "HmacSHA256"))
    return mac.doFinal(from)
}

private fun String.decoded(): ByteArray = Base64.getUrlDecoder().decode(this)

/** Uncompressed: a mark for that, and then the two numbers. */
private fun ECPoint.bytes(): ByteArray = byteArrayOf(UNCOMPRESSED) + affineX.half() + affineY.half()

/** Java puts a zero before one that would else be negative, and leaves out those that are none. */
private fun BigInteger.half(): ByteArray {
    val bytes = toByteArray().takeLast(HALF)
    return ByteArray(HALF - bytes.size) + bytes
}

private fun ByteArray.asKey(): ECPublicKey {
    val (x, y) = drop(1).chunked(HALF).map { BigInteger(1, it.toByteArray()) }
    val curve = AlgorithmParameters.getInstance("EC").apply { init(ECGenParameterSpec(CURVE)) }
    val spec = ECPublicKeySpec(ECPoint(x, y), curve.getParameterSpec(ECParameterSpec::class.java))
    return KeyFactory.getInstance("EC").generatePublic(spec) as ECPublicKey
}
