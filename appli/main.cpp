// Appli « Casque » : la fenêtre (qml/), le fil vers le démon casque-sony, qui tient le seul lien avec le casque, et le son du PC.
// Rien ne tourne quand elle est fermée. Un deuxième lancement ramène la première fenêtre.
#include <PulseAudioQt/Context>
#include <PulseAudioQt/Sink>
#include <QtDBus>
#include <QtGui>
#include <QtNetwork>
#include <QtQml>
#include <QtQuick>

class Demon : public QObject {
    Q_OBJECT
    Q_PROPERTY(QVariantMap etat MEMBER m_etat NOTIFY etatChange)
    Q_PROPERTY(bool muet MEMBER m_muet NOTIFY etatChange)

public:
    Demon()
        : m_dossier(qEnvironmentVariable("XDG_RUNTIME_DIR", "/tmp") + "/casque-sony")
        , m_programme(qEnvironmentVariable("CASQUE_SONY", QDir::homePath() + "/.local/bin/casque-sony"))
    {
        connect(&m_guet, &QFileSystemWatcher::directoryChanged, this, [this] { lireFichier(); m_lent.start(); });
        m_guet.addPath(m_dossier);
        // batterie et codec viennent du programme, pas du fichier : relus 1 s après un changement, et toutes les 30 s
        m_lent.setSingleShot(true);
        m_lent.setInterval(1000);
        connect(&m_lent, &QTimer::timeout, this, &Demon::relire);
        m_tour.setInterval(30000);
        connect(&m_tour, &QTimer::timeout, this, &Demon::relire);
        m_tour.start();
        lireFichier();
        relire();
    }

    // Une valeur neuve remplace celle qui attend : un curseur qui glisse n'envoie que la dernière.
    Q_INVOKABLE void ordre(const QString &ligne)
    {
        const QString quoi = ligne.section(' ', 0, 0);
        m_attente.removeIf([&](const QString &l) { return l.section(' ', 0, 0) == quoi; });
        m_attente << ligne;
        suivant();
    }

signals:
    void etatChange();
    // erreur vide : le casque a pris le réglage
    void repondu(const QString &ordre, const QString &erreur);

private:
    void relire()
    {
        if (m_lecture.state() != QProcess::NotRunning) return;
        disconnect(&m_lecture, nullptr, this, nullptr);
        connect(&m_lecture, &QProcess::finished, this, [this] { fusionner(m_lecture.readAllStandardOutput()); });
        m_lecture.start(m_programme, {"etat"});
    }

    void lireFichier()
    {
        QFile f(m_dossier + "/etat");
        if (f.open(QIODevice::ReadOnly)) fusionner(f.readAll());
        const bool muet = !QFile::exists(m_dossier + "/ordre");
        if (muet != m_muet) {
            m_muet = muet;
            emit etatChange();
        }
    }

    void fusionner(const QByteArray &json)
    {
        const QJsonObject o = QJsonDocument::fromJson(json).object();
        if (o.isEmpty()) return;
        QVariantMap e = m_etat;
        for (auto i = o.begin(); i != o.end(); ++i) e[i.key()] = i.value().toVariant();
        if (e == m_etat) return;
        m_etat = e;
        emit etatChange();
    }

    void suivant()
    {
        if (m_enCours || m_attente.isEmpty()) return;
        m_enCours = true;
        const QString ligne = m_attente.takeFirst();
        auto *s = new QLocalSocket(this);
        auto finir = [this, s, ligne](const QString &erreur) {
            s->disconnect(this);
            s->deleteLater();
            m_enCours = false;
            lireFichier();
            emit repondu(ligne, erreur);
            suivant();
        };
        connect(s, &QLocalSocket::connected, this, [s, ligne] { s->write(ligne.toUtf8() + '\n'); });
        connect(s, &QLocalSocket::disconnected, this, [s, finir] {
            const QString r = QString::fromUtf8(s->readAll()).trimmed();
            finir(r == "ok" ? QString() : r.isEmpty() ? "le programme du casque n'a pas répondu" : r);
        });
        connect(s, &QLocalSocket::errorOccurred, this, [finir](QLocalSocket::LocalSocketError e) {
            if (e != QLocalSocket::PeerClosedError) finir("le programme du casque ne tourne pas");
        });
        s->connectToServer(m_dossier + "/ordre");
    }

    QString m_dossier, m_programme;
    QVariantMap m_etat;
    bool m_muet = false, m_enCours = false;
    QStringList m_attente;
    QFileSystemWatcher m_guet;
    QTimer m_lent, m_tour;
    QProcess m_lecture;
};

// Le volume du casque (sa sortie son sur ce PC) et ce qui joue (MPRIS). Tout arrive par signaux, rien n'est relu en boucle.
class Son : public QObject {
    Q_OBJECT
    // en %, -1 tant que le casque n'est pas une sortie du PC
    Q_PROPERTY(int volume READ volume NOTIFY volumeChange)
    Q_PROPERTY(bool muet READ muet NOTIFY volumeChange)
    // titre, artiste, joue, suivant ; vide si aucun lecteur n'est ouvert
    Q_PROPERTY(QVariantMap morceau MEMBER m_morceau NOTIFY morceauChange)

public:
    Son()
    {
        auto *pa = PulseAudioQt::Context::instance();
        connect(pa, &PulseAudioQt::Context::sinkAdded, this, [this] { chercher(nullptr); });
        connect(pa, &PulseAudioQt::Context::sinkRemoved, this, &Son::chercher);
        chercher(nullptr);

        auto bus = QDBusConnection::sessionBus();
        bus.connect({}, CHEMIN, "org.freedesktop.DBus.Properties", "PropertiesChanged", this,
                    SLOT(change(QString, QVariantMap, QStringList, QDBusMessage)));
        m_guet.setConnection(bus);
        m_guet.setWatchMode(QDBusServiceWatcher::WatchForOwnerChange);
        m_guet.addWatchedService("org.mpris.MediaPlayer2*");
        connect(&m_guet, &QDBusServiceWatcher::serviceOwnerChanged, this, [this](const QString &nom, const QString &avant, const QString &apres) {
            if (m_lecteurs.remove(avant)) choisir();
            if (!apres.isEmpty()) ajouter(nom, apres);
        });
        for (const QString &nom : bus.interface()->registeredServiceNames().value())
            if (nom.startsWith("org.mpris.MediaPlayer2.")) ajouter(nom, bus.interface()->serviceOwner(nom));
    }

    int volume() const { return m_sortie ? qRound(m_sortie->volume() * 100.0 / PulseAudioQt::normalVolume()) : -1; }
    bool muet() const { return m_sortie && m_sortie->isMuted(); }

    Q_INVOKABLE void regler(int pourcent)
    {
        if (!m_sortie) return;
        if (m_sortie->isMuted()) m_sortie->setMuted(false);
        m_sortie->setVolume(qBound(0, pourcent, 100) * PulseAudioQt::normalVolume() / 100);
    }
    Q_INVOKABLE void lecture() { dire(m_morceau["joue"].toBool() ? "Pause" : "Play"); }
    Q_INVOKABLE void suivant() { dire("Next"); }

signals:
    void volumeChange();
    void morceauChange();

private slots:
    void change(const QString &interface, const QVariantMap &neuf, const QStringList &perimes, const QDBusMessage &m)
    {
        if (interface != LECTEUR || !m_lecteurs.contains(m.service())) return;
        fondre(m.service(), neuf);
        if (!perimes.isEmpty()) lire(m.service());
    }

private:
    static constexpr auto CHEMIN = "/org/mpris/MediaPlayer2", LECTEUR = "org.mpris.MediaPlayer2.Player";
    struct Lecteur {
        QVariantMap p;
        int rang = 0;   // le plus grand : le dernier parti
    };

    void chercher(PulseAudioQt::Sink *parti)
    {
        PulseAudioQt::Sink *s = nullptr;
        for (auto *x : PulseAudioQt::Context::instance()->sinks())
            if (x != parti && x->description().startsWith("WH-1000XM")) s = x;
        if (s == m_sortie) return;
        if (m_sortie) m_sortie->disconnect(this);
        m_sortie = s;
        if (s) {
            connect(s, &PulseAudioQt::Sink::volumeChanged, this, &Son::volumeChange);
            connect(s, &PulseAudioQt::Sink::mutedChanged, this, &Son::volumeChange);
        }
        emit volumeChange();
    }

    // playerctld ne fait que répéter un autre lecteur
    void ajouter(const QString &nom, const QString &qui)
    {
        if (qui.isEmpty() || nom.endsWith(".playerctld")) return;
        m_lecteurs[qui];
        lire(qui);
    }

    void lire(const QString &qui)
    {
        auto m = QDBusMessage::createMethodCall(qui, CHEMIN, "org.freedesktop.DBus.Properties", "GetAll");
        m << LECTEUR;
        auto *w = new QDBusPendingCallWatcher(QDBusConnection::sessionBus().asyncCall(m), this);
        connect(w, &QDBusPendingCallWatcher::finished, this, [this, w, qui] {
            w->deleteLater();
            const QDBusPendingReply<QVariantMap> r = *w;
            if (r.isValid() && m_lecteurs.contains(qui)) fondre(qui, r.value());
        });
    }

    void fondre(const QString &qui, const QVariantMap &neuf)
    {
        Lecteur &l = m_lecteurs[qui];
        const bool jouait = l.p["PlaybackStatus"] == "Playing";
        l.p.insert(neuf);
        if (neuf.contains("Metadata")) l.p["Metadata"] = qdbus_cast<QVariantMap>(neuf["Metadata"]);
        if (!jouait && l.p["PlaybackStatus"] == "Playing") l.rang = ++m_rang;
        choisir();
    }

    // celui qui joue, le dernier parti s'ils sont plusieurs ; sinon le dernier qui a joué
    void choisir()
    {
        std::pair<bool, int> mieux{false, -1};
        QVariantMap m;
        m_qui.clear();
        for (auto i = m_lecteurs.cbegin(); i != m_lecteurs.cend(); ++i) {
            const QVariantMap &p = i->p;
            const bool joue = p["PlaybackStatus"] == "Playing";
            if ((!joue && p["PlaybackStatus"] != "Paused") || std::pair(joue, i->rang) <= mieux) continue;
            mieux = {joue, i->rang};
            m_qui = i.key();
            const QVariantMap infos = p["Metadata"].toMap();
            m = {{"titre", infos["xesam:title"]}, {"artiste", infos["xesam:artist"].toStringList().join(", ")}, {"joue", joue}, {"suivant", p["CanGoNext"]}};
        }
        if (m == m_morceau) return;
        m_morceau = m;
        emit morceauChange();
    }

    void dire(const char *ordre)
    {
        if (!m_qui.isEmpty()) QDBusConnection::sessionBus().send(QDBusMessage::createMethodCall(m_qui, CHEMIN, LECTEUR, ordre));
    }

    QPointer<PulseAudioQt::Sink> m_sortie;
    QHash<QString, Lecteur> m_lecteurs;   // par adresse sur le bus
    QString m_qui;
    QVariantMap m_morceau;
    int m_rang = 0;
    QDBusServiceWatcher m_guet;
};

int main(int argc, char **argv)
{
    QGuiApplication app(argc, argv);
    app.setApplicationName("casque-appli");
    app.setApplicationDisplayName("Casque");
    app.setDesktopFileName("fr.glime.casque");

    const QString nom = qEnvironmentVariable("XDG_RUNTIME_DIR", "/tmp") + "/casque-appli";
    QLocalSocket deja;
    deja.connectToServer(nom);
    if (deja.waitForConnected(300)) {
        deja.write(qgetenv("XDG_ACTIVATION_TOKEN") + '\n');
        deja.waitForBytesWritten(300);
        return 0;
    }
    QLocalServer::removeServer(nom);
    QLocalServer seule;
    seule.listen(nom);

    Demon demon;
    Son audio;
    QQmlApplicationEngine moteur;
    moteur.rootContext()->setContextProperty("demon", &demon);
    moteur.rootContext()->setContextProperty("audio", &audio);
    moteur.load(QUrl::fromLocalFile(QCoreApplication::applicationDirPath() + "/../share/casque-appli/Main.qml"));
    if (moteur.rootObjects().isEmpty()) return 1;

    auto *fenetre = qobject_cast<QQuickWindow *>(moteur.rootObjects().first());
    QObject::connect(&seule, &QLocalServer::newConnection, &app, [&] {
        QLocalSocket *s = seule.nextPendingConnection();
        QObject::connect(s, &QLocalSocket::disconnected, s, &QObject::deleteLater);
        QObject::connect(s, &QLocalSocket::readyRead, &app, [s, fenetre] {
            const QByteArray jeton = s->readAll().trimmed();
            if (!jeton.isEmpty()) qputenv("XDG_ACTIVATION_TOKEN", jeton);
            if (fenetre->visibility() == QWindow::Minimized) fenetre->showNormal();
            fenetre->raise();
            fenetre->requestActivate();
        });
    });
    return app.exec();
}

#include "main.moc"
