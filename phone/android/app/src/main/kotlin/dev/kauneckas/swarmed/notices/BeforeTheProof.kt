package dev.kauneckas.swarmed.notices

/**
 * Marks what reaches a host before the user has proven who they are. The lock promises that nothing does,
 * with the one exception that [AddressJob] tells of. So the compiler refuses it to everybody who does not
 * say that they mean it, and nobody else may.
 */
@RequiresOptIn("Before the user has proven who they are only AddressJob may call a host.")
@Retention(AnnotationRetention.BINARY)
@Target(AnnotationTarget.PROPERTY)
annotation class BeforeTheProof
