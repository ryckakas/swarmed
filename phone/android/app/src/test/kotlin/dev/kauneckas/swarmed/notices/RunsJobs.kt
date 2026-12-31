package dev.kauneckas.swarmed.notices

import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.content.Context
import android.os.PersistableBundle
import org.robolectric.shadow.api.Shadow
import org.robolectric.util.ReflectionHelpers

/** What Android has planned for the app. */
internal fun Context.planned(): List<JobInfo> =
    getSystemService(JobScheduler::class.java).allPendingJobs

/** What Android gives a job that it begins, of what that was planned with. */
internal fun begunWith(extras: PersistableBundle): JobParameters =
    Shadow.newInstanceOf(JobParameters::class.java).also {
        ReflectionHelpers.setField(it, "extras", extras)
    }
