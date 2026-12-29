/* Pendant l'installation : quelques repères sur Seda, un toutes les douze secondes. */
import QtQuick 2.15
import calamares.slideshow 1.0

Presentation {
    id: presentation

    Timer {
        interval: 12000
        running: presentation.activatedInCalamares
        repeat: true
        onTriggered: presentation.goToNextSlide()
    }

    Rectangle { anchors.fill: parent; color: "#14111E"; z: -1 }

    component Repere: Slide {
        property alias titre: t.text
        property alias detail: d.text
        Column {
            anchors.centerIn: parent
            width: Math.min(parent.width - 80, 620)
            spacing: 18
            Image {
                anchors.horizontalCenter: parent.horizontalCenter
                source: "logo.png"; width: 96; height: 96; smooth: true; mipmap: true
            }
            Text {
                id: t
                width: parent.width; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.WordWrap
                color: "#F3EFFF"; font.family: "Figtree"; font.pixelSize: 30; font.weight: Font.DemiBold
            }
            Text {
                id: d
                width: parent.width; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.WordWrap
                color: "#A79FC0"; font.family: "Figtree"; font.pixelSize: 17; lineHeight: 1.35
            }
        }
    }

    Repere { titre: "Seda s'installe"; detail: "Quelques minutes suffisent. Ton ordinateur redémarrera ensuite sur ton nouveau système." }
    Repere { titre: "Toutes tes fenêtres d'un coup"; detail: "Appuie sur la touche Super : le bureau s'éloigne et montre tout ce qui est ouvert." }
    Repere { titre: "À ton goût"; detail: "Huit couleurs, clair ou sombre, plusieurs animations : tout se règle dans Apparence Seda." }
    Repere { titre: "Une mise à jour ratée ? Reviens en arrière"; detail: "Une copie du système est faite avant chaque mise à jour. Tu la retrouves dans le menu de démarrage. Tes documents ne bougent pas." }
    Repere { titre: "Tes données restent à toi"; detail: "Avec le chiffrement, un ordinateur perdu ou volé ne livre rien sans ta phrase de passe." }

    function onActivate() { presentation.currentSlide = 0 }
    function onLeave() { }
}
